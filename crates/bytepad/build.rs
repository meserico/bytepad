fn main() {
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    let mut resource = winresource::WindowsResource::new();
    resource.set("ProductName", "BytePad");
    resource.set("FileDescription", "BytePad");
    if let Err(error) = resource.compile() {
        println!("cargo::warning={error}");
    }
}
