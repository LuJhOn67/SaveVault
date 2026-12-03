fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icon.ico");
        res.compile().expect("couldn't embed the icon");
    }
}
