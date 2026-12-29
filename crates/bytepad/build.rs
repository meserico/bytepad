fn main() {
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    let mut resource = winresource::WindowsResource::new();
    resource.set("ProductName", "BytePad");
    resource.set("FileDescription", "BytePad");
    resource.set_icon("../../packaging/icon.ico");
    if let Err(error) = resource.compile() {
        println!("cargo::warning={error}");
    }
}
