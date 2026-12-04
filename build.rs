fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");
    // Built natively on each OS, so the build machine's OS is the target's.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icon.ico");
        res.compile().expect("couldn't embed the icon");
    }
}
