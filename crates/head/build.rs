//! Says which commit the app was built from, for its About screen.

use std::process::Command;

fn main() {
    // The log of the branch head grows with every commit and checkout.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let commit = Command::new("git")
        .args(["log", "-1", "--format=%h, %cs"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok());
    let commit = commit.as_deref().map_or("unknown", str::trim);
    println!("cargo:rustc-env=APP_COMMIT={commit}");
}
