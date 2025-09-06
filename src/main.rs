#![allow(unused_imports)]

use std::env;
use std::fs;
use std::io;
use std::io::{Read, ErrorKind};
use std::fs::OpenOptions;
use std::default::Default;

use std::io::prelude::*;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use flate2::bufread::ZlibDecoder;

use sha::sha1::Sha1;
use sha::utils::{Digest, DigestExt};

fn process_init() {
    if let Err(e) = fs::create_dir(".git") {
        println!("Failed to create .git directory: {e}");
        return;
    }

    if let Err(e) = fs::create_dir(".git/objects") {
        println!("Failed to create .git/objects directory: {e}");
        return;
    }

    if let Err(e) = fs::create_dir(".git/refs") {
        println!("Failed to create .git/refs directory: {e}");
        return;
    }

    if let Err(e) = fs::write(".git/HEAD", "ref: refs/heads/main\n") {
        println!("Failed to create .git/HEAD directory: {e}");
        return;
    }

    println!("Initialized git directory")
}

fn get_token(full_contents: &[u8], sep: u8) -> Option<(String, usize)> {
    let Some(pos) = full_contents.iter().position(|x| *x == sep) else {
        println!("Failed to get object type: {full_contents:?}");
        return None;
    };
    let Some(obj_type) = full_contents.get(0..pos) else {
        println!("Failed to get object type: {full_contents:?}");
        return None;
    };
    let obj_type_v = Vec::from(obj_type);
    let obj_type_s = match String::from_utf8(obj_type_v) {
        Ok(s) => s,
        Err(e) => {
            println!("Failed to get object type: {full_contents:?}: {e}");
            return None;
        }
    };
    Some((obj_type_s, pos))
}

fn get_token_usize(full_contents: &[u8], sep: u8) -> Option<(usize, usize)> {
    let Some((num, pos)) = get_token(full_contents, sep) else {
        return None;
    };

    let num = match num.parse::<usize>() {
        Ok(n) => n,
        Err(e) => {
            println!("{num:?}: Failed to parse number: {e}");
            return None;
        }
    };

    return Some((num, pos));
}

fn read_git_obj_header (obj_sha: &str, full_contents: &mut Vec<u8>) -> Option<(usize, String, usize)> {
    if obj_sha.len() != 40 {
        println!("{obj_sha}: not 40 characters. Invalid SHA");
        return None;
    }

    let Some((obj_dir, obj_file)) = obj_sha.split_at_checked(2) else {
        println!("Failed to get dir and file components.");
        return None;
    };

    let obj_full_path = format!(".git/objects/{obj_dir}/{obj_file}");
    let mut f = match OpenOptions::new().read(true).open(&obj_full_path) {
        Ok(f) => f,
        Err(e) => {
            println!("{obj_full_path}: Failed to open blob file: {e}");
            return None;
        }
    };

    let mut obj_bytes = Vec::<u8>::new();
    if let Err(e) = f.read_to_end(&mut obj_bytes) {
        println!("Failed to read contents of the blob file: {e}");
        return None;
    }

    let mut z = ZlibDecoder::new(&obj_bytes[..]);
    //let mut full_contents = Vec::<u8>::new();
    if let Err(e) = z.read_to_end(full_contents) {
        println!("Failed to decompress blob contents: {e}");
        return None;
    }

    let mut cur_pos = 0_usize;
    let Some((obj_type, pos)) = get_token(&full_contents[cur_pos..], b' ') else {
        return None;
    };
    cur_pos += pos + 1;

    let Some((obj_size, pos)) = get_token_usize(&full_contents[cur_pos..], b'\0') else {
        return None;
    };
    cur_pos += pos + 1;

    Some((cur_pos, obj_type, obj_size))
}

fn read_git_blob_contents(mut full_contents: Vec<u8>, cur_pos: usize, obj_size: usize)
    -> Option<String> {

    full_contents.drain(0..cur_pos);
    if full_contents.len() > obj_size {
        full_contents.drain(obj_size..);
    }

    let blob_contents = match String::from_utf8(full_contents) {
        Ok(s) => s,
        Err(e) => {
            println!("Contents aren't valid UTF-8: {e}");
            return None;
        }
    };

    Some(blob_contents)
}

fn read_git_tree_contents (mut full_contents: Vec<u8>, mut cur_pos: usize, obj_size: usize, 
    name_only: bool)
    -> Option<String> {

    full_contents.drain(0..cur_pos); cur_pos = 0;
    if full_contents.len() > obj_size {
        full_contents.drain(obj_size..);
    }

    let mut tree_contents = String::new();
    while cur_pos < obj_size {

        let Some((mode, pos)) = get_token(&full_contents[cur_pos..obj_size], b' ') else {
            return None;
        };
        cur_pos += pos + 1; 


        let Some((name, pos)) = get_token(&full_contents[cur_pos..obj_size], b'\0') else {
            return None;
        };
        cur_pos += pos + 1; 

        let Some(sha_bin) = &full_contents[cur_pos..obj_size].get(0..20) else {
            println!("Didn't find the SHA digest in the entry.");
            return None;
        };
        cur_pos += 20; 

        let sha_hex = sha_bin.iter()
                        .map(|x| format!("{:02x}", x))
                        .fold(String::new(), |a, c| a + &c);
        

        if !name_only {
            tree_contents += &format!("{mode:0>6}");

            let blob_modes = ["100644", "100755", "120000"];
            let tree_mode = "40000";
            if blob_modes.iter().any(|m| mode == *m) {
                tree_contents += " blob";
            } else if mode == tree_mode {
                tree_contents += " tree";
            } else {
                tree_contents += " qwer";
            }

            tree_contents += &format!(" {sha_hex}\t");
        }
        tree_contents += &format!("{name}");

        if cur_pos < obj_size {
           tree_contents.push('\n'); 
        }
    }

    tree_contents.push('\n'); 

    Some(tree_contents)
}

fn process_cat_file(args: Vec<String>) {
    let Some(switch) = args.get(2) else {
        println!("Didn't get sub-command for cat-file cmd");
        return;
    };
    if switch != "-p" {
        println!("Didn't get -p sub-command for cat-file cmd");
        return;
    }

    let Some(blob_sha) = args.get(3) else {
        println!("Didn't get blob SHA for cat-file -p cmd");
        return;
    };

    let mut full_contents = Vec::<u8>::new();
    let Some((cur_pos, obj_type, obj_size)) = read_git_obj_header
                                                (blob_sha, &mut full_contents) else {
        return;
    };

    if obj_type != "blob" {
        println!("Not a blob, it's a {obj_type}. Returning.");
        return;
    }
    let Some(blob_contents) = read_git_blob_contents
                                (full_contents, cur_pos, obj_size) else {
        return;
    };

    print!("{}", blob_contents);
}

fn process_hash_object(args: Vec<String>) {
    let Some(switch) = args.get(2) else {
        println!("Didn't get sub-command for cat-file cmd");
        return;
    };
    if switch != "-w" {
        println!("Didn't get -p sub-command for cat-file cmd");
        return;
    }

    let Some(file_name) = args.get(3) else {
        println!("Didn't get blob SHA for cat-file -p cmd");
        return;
    };

    let mut f = match OpenOptions::new().read(true).open(file_name) {
        Ok(f) => f,
        Err(e) => {
            println!("{file_name}: Failed to open file: {e}");
            return;
        }
    };

    let mut file_bytes = Vec::<u8>::new();
    if let Err(e) = f.read_to_end(&mut file_bytes) {
        println!("{file_name}: Failed to read file contents: {e}");
        return;
    }
    let file_size = file_bytes.len();
    let header = format!("blob {file_size}\0");
    //println!("header: {header}");

    let mut blob_vec = Vec::from(header);
    blob_vec.append(&mut file_bytes);

    let mut sha1 = Sha1::default();
    sha1.digest(&blob_vec[..]);

    let hash_text = sha1.to_hex();
    let Some((obj_dir, obj_file)) = hash_text.split_at_checked(2) else {
        println!("Failed to get dir and file from hash text.");
        return;
    };

    let full_dir_path = format!(".git/objects/{obj_dir}");
    if let Err(e) = fs::create_dir(&full_dir_path) {
        if e.kind() != ErrorKind::AlreadyExists {
            println!("{full_dir_path}: Failed to create dir: {e}");
            return;
        }
    }

    let full_file_path = format!(".git/objects/{obj_dir}/{obj_file}");
    let mut f = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true).open(&full_file_path) {
        Ok(f) => f,
        Err(e) => {
            println!("{full_file_path}: Failed to open file: {e}");
            return;
        },
    };
    println!("{}", sha1.to_hex());

    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    if let Err(e) = e.write_all(&blob_vec) {
        println!("Failed to compress blob contents: {e}");
        return;
    }

    let compressed = match e.finish() {
        Ok(c) => c,
        Err(e) => {
            println!("Failed to compress blob contents: {e}");
            return;
        }
    };

    if let Err(e) = f.write_all(&compressed[..]) {
        println!("Failed to write compressed contents to file: {e}");
        return;
    }
}

fn process_ls_tree(args: Vec<String>) {

    let Some(arg_two) = args.get(2) else {
        println!("Insufficient arguments. Need at least 1 argument for ls-tree");
        return;
    };

    let name_only;  
    let tree_sha;
    if arg_two == "--name-only" {
        name_only = true;
        let Some(sha) = args.get(3) else {
            println!("Didn't get tree SHA for ls-tree --name-only cmd");
            return;
        };
        tree_sha = sha;
    } else {
        name_only = false;
        tree_sha = arg_two;
    }

    //read_git_tree_obj(&tree_sha);

    let mut full_contents = Vec::<u8>::new();
    let Some((cur_pos, obj_type, obj_size)) = read_git_obj_header
                                                (tree_sha, &mut full_contents) else {
        return;
    };

    if obj_type != "tree" {
        println!("Not a tree. It's a {obj_type}. Returning.");
        return;
    }

    let Some(tree_contents) = read_git_tree_contents
                                (full_contents, cur_pos, obj_size, name_only) else {
        return;
    };
    print!("{tree_contents}");
}

fn main() {

     let args: Vec<String> = env::args().collect();
     let Some(cmd) = args.get(1) else {
         return;
     };
     let cmd = cmd.clone();

     match cmd.as_str() {
         "init" => process_init(),
         "cat-file" => process_cat_file(args),
         "hash-object" => process_hash_object(args),
         "ls-tree" => process_ls_tree(args),
         _ => { println!("unknown command: {}", cmd)},
     }
}
