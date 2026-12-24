fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("app_icon.ico");
        res.set("ProductName", "AlwaysRotate");
        res.set("FileDescription", "AlwaysRotate - Rotador interactivo de ventanas");
        res.compile().expect("Failed to compile Windows resources");
    }
}
