use std::env;
use std::fs::File;
use std::path::Path;

fn generate_rgba_icon(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let center = (size as f32) / 2.0;
    let radius = (size as f32) * 0.44;

    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= radius {
                let scale = (size as f32) / 64.0;
                let moon_outer = ((dx + 3.0 * scale).powi(2) + (dy + 2.0 * scale).powi(2)).sqrt()
                    <= 14.0 * scale;
                let moon_inner = ((dx - 4.0 * scale).powi(2) + (dy + 5.0 * scale).powi(2)).sqrt()
                    <= 12.0 * scale;

                if moon_outer && !moon_inner {
                    rgba[idx] = 76;
                    rgba[idx + 1] = 141;
                    rgba[idx + 2] = 245;
                    rgba[idx + 3] = 255;
                } else {
                    rgba[idx] = 24;
                    rgba[idx + 1] = 28;
                    rgba[idx + 2] = 38;
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
    rgba
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = env::var("OUT_DIR").unwrap();
    let ico_path = Path::new(&out_dir).join("app_icon.ico");

    // Генерируем полноценный .ico с несколькими разрешениями
    let mut icon_dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [32, 64, 256] {
        let rgba = generate_rgba_icon(size);
        let image = ico::IconImage::from_rgba_data(size as u32, size as u32, rgba);
        icon_dir.add_entry(ico::IconDirEntry::encode(&image).unwrap());
    }
    let file = File::create(&ico_path).expect("Не удалось создать app_icon.ico");
    icon_dir
        .write(file)
        .expect("Не удалось записать app_icon.ico");

    // На Windows вшиваем .ico прямо в ресурсы .exe
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "Sleep Timer");
        res.set(
            "FileDescription",
            "Cross-platform sleep and hibernate timer",
        );
        res.set("CompanyName", "d4ilyf4k");
        res.set("OriginalFilename", "SleepTimer.exe");
        res.set("LegalCopyright", "Copyright (c) 2026 d4ilyf4k");
        res.compile().expect("Не удалось вшить ресурсы в .exe");
    }
}
