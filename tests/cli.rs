use std::process::Command;
use std::fs;
use std::env;

use colored::Colorize;

use std::io::ErrorKind;

const TESTER:&'static str = "[tester]";
//const PROGRAM:&'static str = "[program]";

fn git_init_setup() -> bool {
    let new_dir = "/tmp/tmp-123";

    if let Err(e) = fs::remove_dir_all(new_dir) {
        if e.kind() != ErrorKind::NotFound {
            println!("{TESTER} Failed to remove ./tmp: {}", e.kind());
            return false;
        }

    }

    if let Err(e) = fs::create_dir(new_dir) {
        println!("{TESTER} Failed to create {new_dir}: {e}");
        return false;
    }

    if let Err(e) = env::set_current_dir(new_dir) {
        println!("{TESTER:?} Failed to cd to {new_dir}: {e}");
        return false;
    }

    true
}

fn git_init_teardown() -> bool {

    let new_dir = "/tmp/tmp-123";
    if let Err(e) = fs::remove_dir_all(new_dir) {
        if e.kind() != ErrorKind::NotFound {
            println!("{TESTER} Failed to remove {new_dir}: {}", e.kind());
            return false;
        }
    }

    true
}

#[test]
fn git_init() {
    let tester = TESTER.on_blue().white();
    let cur_dir = env::current_dir().unwrap();
    let cc_git = format!("{}/target/debug/codecrafters-git", cur_dir.display());
    assert!(git_init_setup());

    let mut cmd = Command::new(cc_git); cmd.arg("init");
    eprintln!("{tester} Running tests for: Initialize the .git directory", );
    eprintln!("{tester} $ codecrafters-git init");
    let res = cmd.output();
    if let Err(ref e) = res {
        println!("{e}");
    }
    assert!(res.is_ok());

    let mut cmd = Command::new("find"); cmd.arg("./");
    let res = cmd.output(); assert!(res.is_ok());
    let out = String::from_utf8(res.unwrap().stdout).unwrap();
    let expected_out = 
r#"./
./.git
./.git/refs
./.git/objects
./.git/HEAD
"#;
    assert_eq!(out, expected_out);
    eprintln!("{tester} Found .git, .git/refs, .git/objects and .git/HEAD files");
    eprintln!("{tester} {}", "Test passed".on_cyan().black());


    assert!(git_init_teardown());
}
