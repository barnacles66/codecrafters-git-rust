#![allow(unused_imports)]

use std::env;
use std::fs;
use std::io;
use std::io::{Read, ErrorKind};
use std::fs::OpenOptions;
use std::default::Default;
use std::path::PathBuf;
use std::fs::{FileType, DirEntry};

use std::io::prelude::*;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use flate2::bufread::ZlibDecoder;

use sha::sha1::Sha1;
use sha::utils::{Digest, DigestExt};

use is_executable::is_executable;

use std::process::{ExitCode, Command, Child};

use std::time::SystemTime;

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
    let (num, pos) = get_token(full_contents, sep)?;

    let num = match num.parse::<usize>() {
        Ok(n) => n,
        Err(e) => {
            println!("{num:?}: Failed to parse number: {e}");
            return None;
        }
    };

    Some((num, pos))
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
    let (obj_type, pos) = get_token(&full_contents[cur_pos..], b' ')?;
    cur_pos += pos + 1;

    let (obj_size, pos) = get_token_usize(&full_contents[cur_pos..], b'\0')?;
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

/* TODO: Also cat tree objects using ls-tree code */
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

fn write_git_obj(obj_vec: &Vec<u8>) -> Option<Sha1> {
    let mut sha1 = Sha1::default();
    sha1.digest(&obj_vec[..]);

    let hash_text = sha1.to_hex();
    let Some((obj_dir, obj_file)) = hash_text.split_at_checked(2) else {
        println!("Failed to get dir and file from hash text.");
        return None;
    };

    let full_dir_path = format!(".git/objects/{obj_dir}");
    if let Err(e) = fs::create_dir(&full_dir_path) {
        if e.kind() != ErrorKind::AlreadyExists {
            println!("{full_dir_path}: Failed to create dir: {e}");
            return None;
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
            return None;
        },
    };

    let mut e = ZlibEncoder::new(Vec::new(), Compression::default());
    if let Err(e) = e.write_all(obj_vec) {
        println!("Failed to compress blob contents: {e}");
        return None;
    }

    let compressed = match e.finish() {
        Ok(c) => c,
        Err(e) => {
            println!("Failed to compress blob contents: {e}");
            return None;
        }
    };

    if let Err(e) = f.write_all(&compressed[..]) {
        println!("Failed to write compressed contents to file: {e}");
        return None;
    }

    Some(sha1)
}

fn write_blob(file_name: &str) -> Option<Sha1> {
    let mut f = match OpenOptions::new().read(true).open(file_name) {
        Ok(f) => f,
        Err(e) => {
            println!("{file_name}: Failed to open file: {e}");
            return None;
        }
    };

    let mut file_bytes = Vec::<u8>::new();
    if let Err(e) = f.read_to_end(&mut file_bytes) {
        println!("{file_name}: Failed to read file contents: {e}");
        return None;
    }
    let file_size = file_bytes.len();
    let header = format!("blob {file_size}\0");
    //println!("header: {header}");

    let mut blob_vec = Vec::from(header);
    blob_vec.append(&mut file_bytes);

    write_git_obj(&blob_vec)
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

    let Some(mut blob_sha) = write_blob(file_name) else {
        return;
    };
    println!("{}", blob_sha.to_hex());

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

fn write_file_entry(file_name: &String, full_path: &String, _tabs: &String) -> Option<(String, Vec<u8>)> {

    let Some(mut blob_sha) = write_blob(&full_path) else {
        return None;
    };

    let mode = match is_executable(&full_path) {
        true => "100755",
        false => "100644",
    };

    let mut buf = Vec::<u8>::new();
    buf.append(&mut Vec::from(String::from(mode)));
    buf.push(b' ');
    buf.append(&mut Vec::from(file_name.clone()));
    buf.push(b'\0');
    buf.append(&mut blob_sha.to_bytes());

    /*
    eprintln!("{tabs}{mode} {} {}", 
        file_path.file_name().unwrap().to_string_lossy().into_owned(),
        blob_sha.to_hex(),
        );
    */

    Some((blob_sha.to_hex(), buf))
}

fn is_file_or_dir(entry: &DirEntry) -> bool {
     let Ok(t) = entry.file_type() else {
         return false;
     };
     if t.is_dir() || t.is_file() {
         true
     } else {
         false
     }
}

fn not_git_dir(name_path_ftype: &(String, String, FileType)) -> bool {
    let (name, _path, ftype) = name_path_ftype;
    if ftype.is_dir() && name == ".git" {
        false
    } else {
        true
    }

}

fn get_name_path_type(entry: &DirEntry) -> (String, String, FileType) {
    let file_name = entry.path().file_name().unwrap().to_string_lossy().into_owned();
    let full_path = entry.path().to_string_lossy().into_owned();
    let file_type = entry.file_type().unwrap();
    (file_name, full_path, file_type)
}

/* Look to use OsString, Path etc instead of String as input */
fn process_write_tree(file_name: &String, full_path: &String, depth: usize) -> Option<(String, Vec<u8>)> {
    let mut tabs = String::new();
    (0..depth).for_each(|_| tabs.push('\t'));

    let dir_entries = match fs::read_dir(&full_path) {
        Ok(entries) => entries,
        Err(e) => {
            println!("Failed to read dir: {e}");
            return None;
        }
    };

    let mut entries 
        = dir_entries
        .filter(|res| res.is_ok())
        .flatten()
        .filter(is_file_or_dir)
        .map(|entry| get_name_path_type(&entry))
        .filter(not_git_dir)
        .collect::<Vec::<(String, String, FileType)>>();

    /* Entries in the tree object need to be sorted alphabetically */
    entries.sort_by(|name_path_a, name_path_b| name_path_a.0.cmp(&name_path_b.0));

    let buffers = entries.iter()
        .filter_map(|(name, path, ftype)| {
            if ftype.is_file() {
                write_file_entry(name, path, &tabs)
            } else {
                process_write_tree(name, path, depth+1)
            }
        })
        .map(|(_sha, buf)| buf)
        .fold(Vec::<Vec::<u8>>::new(), |mut a, c| {
            a.push(c);
            a
        });

    let mut body = buffers
                .into_iter()
                .flatten()
                .collect::<Vec<u8>>();
    let total_len = body.len();

    let mut header = Vec::<u8>::new();
    header.append(&mut Vec::from(String::from("tree ")));
    header.append(&mut Vec::from(format!("{total_len}\0")));
    header.append(&mut body);

    let Some(mut tree_sha) = write_git_obj(&header) else {
        return None;
    };

    let mut buf = Vec::<u8>::new();
    buf.append(&mut Vec::from(String::from("40000")));
    buf.push(b' ');
    buf.append(&mut Vec::from(
            file_name.clone()
            ));
    buf.push(b'\0');
    buf.append(&mut tree_sha.to_bytes());

    eprintln!("{tabs}040000 {} {}", 
        file_name,
        tree_sha.to_hex(),
        );

    Some((tree_sha.to_hex(), buf))
}

fn process_commit_tree(args: Vec<String>) {
    if args.len() < 4 {
        println!("Too few arguments!");
        return;
    }

    /* 0 = program-name, 1 = commit-tree */
    let mut arg_idx = 2;
    let tree_sha = args.get(arg_idx).unwrap().clone(); arg_idx += 1;
    let mut _tree_sha_bin = match hex::decode(&tree_sha) {
        Ok(b) => b,
        Err(e) => {
            println!("{tree_sha} is not a valid hex string: {e}");
            return;
        }
    };


    let mut switch = args.get(arg_idx).unwrap(); arg_idx += 1;
    let mut parent_commits = Vec::<String>::new();
    if switch == "-p" {
        let parent_commit = args.get(arg_idx).unwrap(); arg_idx += 1;
        let _parent_commit_bin = match hex::decode(parent_commit) {
            Ok(b) => b,
            Err(e) => {
                println!("{parent_commit} is not a valid hex string: {e}");
                return;
            }
        };
        parent_commits.push(parent_commit.clone());
        if args.len() < 6 {
            println!("Too few arguments!!");
            return;
        }
        switch = args.get(arg_idx).unwrap(); arg_idx += 1;
    }

    let commit_msg;
    if switch == "-m" {
        commit_msg = args.get(arg_idx).unwrap().clone(); //arg_idx += 1;
    } else {
        commit_msg = String::new();
    }

    if commit_msg.is_empty() {
        println!("Commit msg not provided.");
        return;
    }
    //eprintln!("commit-tree {tree_sha} -p {:?} -m {}", parent_commits, commit_msg);


    let mut body = Vec::<u8>::new();
    body.append(&mut Vec::from(String::from("tree ")));
    body.append(&mut Vec::from(format!("{tree_sha}\n")));
    
    while let Some(c) = parent_commits.pop() {
        body.append(&mut Vec::from(format!("parent {c}\n")));
    }

    /* author */
    let n = match SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        Ok(n) => n,
        Err(e) => {
            println!("Failed to fetch system time: {e}");
            return;
        }
    };
    let author = format!("author Gautham <gautham@abc.com> {} +0530\n", n.as_secs());
    body.append(&mut Vec::from(author));

    /* committer */
    let committer = format!("committer Gautham <gautham@abc.com> {} +0530\n", n.as_secs());
    body.append(&mut Vec::from(committer));

    /* Empty line */
    body.push(b'\n');

    body.append(&mut Vec::from(format!("{commit_msg}\n")));
    let total_len = body.len();

    let mut header = Vec::<u8>::new();
    header.append(&mut Vec::from(String::from("commit ")));
    header.append(&mut Vec::from(format!("{total_len}\0")));
    header.append(&mut body);

    let Some(mut commit_sha) = write_git_obj(&header) else {
        return;
    };

    println!("{}", commit_sha.to_hex());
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
         "write-tree" => {

             /*
            let mut cmd = Command::new("find");
            cmd.arg("./");
            let output = match cmd.output() {
                Ok(o) => o,
                Err(e) => {
                    println!("Failed to run find: {e}");
                    return;
                },
            };
            let output_str = String::from_utf8(output.stdout).unwrap();
            eprintln!("{}", output_str);
             */

             if let Err(e) = fs::create_dir_all(".git/objects") {
                 println!("Failed to create .git/objects directory: {e}");
                 return;
             }
             
            let cur_dir = match env::current_dir() {
                Ok(d) => d,
                Err(e) => {
                    println!("Failed to get current directory: {e}");
                    return;
                }
            };
            let file_name = cur_dir.file_name().unwrap().to_string_lossy().into_owned();
            let full_path = cur_dir.to_string_lossy().into_owned();
            let Some((sha_hex, _)) = process_write_tree(&file_name, &full_path, 1) else {
                return;
            };
            println!("{sha_hex}");
         },
         "commit-tree" => process_commit_tree(args),
         _ => { println!("unknown command: {}", cmd)},
     }
}
