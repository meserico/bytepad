use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use fontique::{Collection, CollectionOptions, SourceCache};
use std::sync::Arc;

static INTER: &[u8] = include_bytes!("../../assets/fonts/Inter.ttf");
static MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono.ttf");

fn collection() -> Collection {
    Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    })
}

pub fn families() -> Vec<String> {
    let mut names: Vec<String> = collection()
        .family_names()
        .filter(|name| !name.starts_with('.'))
        .map(str::to_owned)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

fn system(name: &str) -> Option<FontData> {
    let mut collection = collection();
    let family = collection.family_by_name(name)?;
    let font = family.default_font()?;
    let blob = SourceCache::default().get(font.source())?;
    let mut data = FontData::from_owned(blob.data().to_vec());
    data.index = font.index();
    Some(data)
}

pub fn install(ctx: &Context, editor: Option<&str>) {
    let mut fonts = FontDefinitions::empty();
    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    };
    add("inter", FontData::from_static(INTER));
    add("mono", FontData::from_static(MONO));
    let mut mono = vec!["mono".to_owned(), "inter".to_owned()];
    if let Some(data) = editor.and_then(system) {
        add("editor", data);
        mono.insert(0, "editor".into());
    }
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["inter".into(), "mono".into()],
    );
    fonts.families.insert(FontFamily::Monospace, mono);
    ctx.set_fonts(fonts);
}
