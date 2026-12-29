use eframe::egui::{
    Color32, ColorImage, Context, IconData, Id, Painter, Rect, TextureFilter, TextureHandle, TextureOptions, pos2,
};

const PNG: &[u8] = include_bytes!("../../../../packaging/linux/icons/256.png");

pub fn icon() -> IconData {
    eframe::icon_data::from_png_bytes(PNG).unwrap_or_default()
}

fn texture(ctx: &Context) -> TextureHandle {
    let id = Id::unique("bytepad_logo");
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let icon = icon();
    let image = ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
    let texture = ctx.load_texture("logo", image, options);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

pub fn paint(painter: &Painter, rect: Rect) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture(painter.ctx()).id(), rect, whole, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_embedded_icon_decodes() {
        assert_eq!((super::icon().width, super::icon().height), (256, 256));
    }
}
