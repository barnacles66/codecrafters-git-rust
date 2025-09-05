#![allow(unused_imports)]

use std::env;
use std::fs;
use std::io;
use std::io::prelude::*;
use std::io::Read;
use std::fs::OpenOptions;
use flate2::bufread::ZlibDecoder;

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
    if blob_sha.len() != 40 {
        println!("{blob_sha}: not 40 characters. Invalid SHA");
    }

    let Some((obj_dir, obj_file)) = blob_sha.split_at_checked(2) else {
        println!("Failed to get dir and file components.");
        return;
    };

    let blob_full_path = format!(".git/objects/{obj_dir}/{obj_file}");
    let mut f = match OpenOptions::new().read(true).open(&blob_full_path) {
        Ok(f) => f,
        Err(e) => {
            println!("{blob_full_path}: Failed to open blob file: {e}");
            return;
        }
    };

    let mut blob_bytes = Vec::<u8>::new();
    if let Err(e) = f.read_to_end(&mut blob_bytes) {
        println!("Failed to read contents of the blob file: {e}");
        return;
    }

    let mut z = ZlibDecoder::new(&blob_bytes[..]);
    let mut s = String::new();
    if let Err(e) = z.read_to_string(&mut s) {
        println!("Failed to decompress blob contents: {e}");
        return;
    }

    let Some((obj_type, rest)) = s.split_once(' ') else {
        println!("Failed to get object type: {s}");
        return;
    };

    if obj_type.trim_end() != "blob" {
        println!("It's not a blob. Returning");
        return;
    }

    let Some((blob_size, rest)) = rest.split_once('\0') else {
        println!("Failed to get the size");
        return;
    };

    let blob_size = match blob_size.parse::<usize>() {
        Ok(sz) => sz,
        Err(e) => {
            println!("Failed to parse size string: {blob_size}: {e}");
            return;
        },
    };

    let Some(contents) = rest.get(0..blob_size) else {
        println!("Failed to get the contents from the blob.");
        return;
    };
    print!("{contents}");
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
         _ => { println!("unknown command: {}", cmd)},
     }
}
