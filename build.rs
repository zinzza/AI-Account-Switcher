// 아이콘, 버전 정보, 매니페스트를 exe 에 넣는다. 릴리즈할 때는 APP_VERSION 으로 태그의 버전을 받는다.
fn main() {
    println!("cargo:rerun-if-env-changed=APP_VERSION");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let version = std::env::var("APP_VERSION")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=APP_VERSION={version}");

    // 1.2.3 → 1.2.3.0 의 숫자 버전. "-beta" 같은 꼬리표는 뺀다.
    let number = version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .chain(std::iter::repeat("0"))
        .take(4)
        .fold(0u64, |n, part| n << 16 | part.parse::<u16>().unwrap_or(0) as u64);

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_manifest_file("app.manifest")
        .set_icon("assets/icon.ico")
        .set_language(0x0412)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, number)
        .set("ProductName", "AI Account Switcher")
        .set("FileDescription", "AI Account Switcher")
        .set("OriginalFilename", "AIAccountSwitcher.exe")
        .set("ProductVersion", &version)
        .set("FileVersion", &version);
    resource.compile().expect("리소스를 만들지 못했습니다");
}
