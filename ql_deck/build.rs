//! Gives the program its icon on Windows.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=assets/ql_deck.ico");
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|target| target == "windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/ql_deck.ico")
            .set("ProductName", "QL Deck")
            .set("FileDescription", "QL Deck")
            .compile()?;
    }
    Ok(())
}
