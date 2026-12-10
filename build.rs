fn main() {
    slint_build::compile("ui/app.slint").expect("Slint build failed");
    // Built natively on each OS, so the build machine's OS is the target's.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icon.ico");
        // Full version info: unsigned programs without it look more suspicious to antivirus guesses.
        res.set("FileDescription", "SaveVault - game save backup");
        res.set("ProductName", "SaveVault");
        res.set("CompanyName", "SaveVault (github.com/LuJhOn67/SaveVault)");
        res.set("LegalCopyright", "SaveVault contributors");
        res.compile().expect("couldn't embed the icon");
    }
}
