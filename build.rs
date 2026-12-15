fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/zsplit.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/zsplit.ico")
            .compile()
            .expect("Windows SDK resource compiler");
    }
}
