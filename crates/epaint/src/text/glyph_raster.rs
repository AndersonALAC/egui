//! Shared outline/coverage route for the UI atlas and document text pages.
//! Document callers rasterize at their destination density, independent of atlas limits.
use skrifa::MetadataProvider as _;
use vello_cpu::{color, kurbo};
pub use vello_cpu::peniko::Compose;
pub use vello_cpu::peniko::{BlendMode as EncodedBlendMode, Mix as EncodedMix};
/// The coverage producer's existing colour quantization, also used by decoded
/// high-depth image paints entering its encoded eight-bit logical canvas.
pub fn rgba8(channels:[f32;4])->[u8;4] {
    color::AlphaColor::<color::Srgb>::new(channels).to_rgba8().to_u8_array()
}

/// Immutable image input of the same encoded coverage producer. Decoding and
/// colour conversion belong to the document's existing image importer.
#[derive(Clone, Debug)]
pub struct CoverageImage {
    pub width: u16,
    pub height: u16,
    pixmap: std::sync::Arc<vello_cpu::Pixmap>,
}
impl CoverageImage {
    pub fn from_rgba8(width:u32,height:u32,rgba:&[u8])->Result<Self,String> {
        let width=u16::try_from(width).map_err(|_|"Coverage image width exceeds the native image limit")?;
        let height=u16::try_from(height).map_err(|_|"Coverage image height exceeds the native image limit")?;
        if width==0 || height==0 || rgba.len()!=usize::from(width)*usize::from(height)*4 {
            return Err("Coverage image requires a complete nonempty RGBA8 buffer".into());
        }
        let data=rgba.chunks_exact(4).map(|p|
            color::AlphaColor::<color::Srgb>::new([p[0],p[1],p[2],p[3]].map(|v|f32::from(v)/255.0))
                .premultiply().to_rgba8()).collect();
        Ok(Self {width,height,pixmap:std::sync::Arc::new(vello_cpu::Pixmap::from_parts(data,width,height))})
    }
    pub fn retained_bytes(&self)->u64 {u64::from(self.width)*u64::from(self.height)*4}
}


/// Family metadata uses the same parser as outline coverage; no host font lookup.
pub fn font_name(bytes: &[u8]) -> Result<String, String> {
    let font = skrifa::FontRef::from_index(bytes, 0).map_err(|error| error.to_string())?;
    let name = font.localized_strings(skrifa::string::StringId::FAMILY_NAME)
        .english_or_first().ok_or("Font has no family name")?.to_string();
    if name.is_empty() { return Err("Font has no family name".into()); }
    Ok(name)
}

pub fn outline(bytes:&[u8],face:u32,glyph:u32,size:f32,coords:&[i16])->Result<kurbo::BezPath,String> {
    let mut path=kurbo::BezPath::new();
    draw_outline(bytes,face,glyph,size,coords,&mut VelloPen {path:&mut path,x_offset:0.0})?;
    Ok(path)
}
/// An admission decorator over the same outline producer, for untrusted drawing programs.
/// Exceeding the caller's geometry bound refuses the frame; it never simplifies an outline.
pub fn outline_bounded(bytes:&[u8],face:u32,glyph:u32,size:f32,coords:&[i16],limit:usize)->Result<kurbo::BezPath,String> {
    let mut path=kurbo::BezPath::new();
    let mut pen=BoundedPen {inner:VelloPen {path:&mut path,x_offset:0.0},remaining:limit,exceeded:false};
    draw_outline(bytes,face,glyph,size,coords,&mut pen)?;
    if pen.exceeded {return Err("Text outline geometry budget exceeded".into());}
    Ok(path)
}
fn draw_outline(bytes:&[u8],face:u32,glyph:u32,size:f32,coords:&[i16],pen:&mut impl skrifa::outline::OutlinePen)->Result<(),String> {
    let font=skrifa::FontRef::from_index(bytes,face).map_err(|e|e.to_string())?;
    let glyphs=font.outline_glyphs();let outline=glyphs.get(skrifa::GlyphId::new(glyph)).ok_or("Missing glyph outline")?;
    let location=coords.iter().map(|v|skrifa::instance::NormalizedCoord::from_bits(*v)).collect::<Vec<_>>();
    outline.draw(skrifa::outline::DrawSettings::unhinted(skrifa::instance::Size::new(size),location.as_slice()),pen).map(|_| ()).map_err(|e|e.to_string())
}
struct BoundedPen<'a> {inner:VelloPen<'a>,remaining:usize,exceeded:bool}
impl BoundedPen<'_> {
    fn admit(&mut self)->bool {if self.remaining==0 {self.exceeded=true;false} else {self.remaining-=1;true}}
}
impl skrifa::outline::OutlinePen for BoundedPen<'_> {
    fn move_to(&mut self,x:f32,y:f32){if self.admit(){self.inner.move_to(x,y);}}
    fn line_to(&mut self,x:f32,y:f32){if self.admit(){self.inner.line_to(x,y);}}
    fn quad_to(&mut self,a:f32,b:f32,x:f32,y:f32){if self.admit(){self.inner.quad_to(a,b,x,y);}}
    fn curve_to(&mut self,a:f32,b:f32,c:f32,d:f32,x:f32,y:f32){if self.admit(){self.inner.curve_to(a,b,c,d,x,y);}}
    fn close(&mut self){if self.admit(){self.inner.close();}}
}

/// Premultiplied sRGB RGBA coverage, identical to the font atlas's rasterization.
pub fn rasterize_paths<'a>(
    width: u16,
    height: u16,
    paths: impl IntoIterator<Item = (&'a kurbo::BezPath, kurbo::Affine, [u8; 4])>,
    clip: Option<(&kurbo::BezPath, kurbo::Affine)>,
) -> vello_cpu::Pixmap {
    let begin = clip.map(|(path, transform)| PathCommand::Clip {path,transform});
    let end = clip.map(|_|PathCommand::PopClip);
    rasterize_path_commands(width, height, begin.into_iter().chain(paths.into_iter().map(
        |(path,transform,color)|PathCommand::Fill {path,transform,color,compose:Compose::SrcOver}
    )).chain(end))
}

/// Ordered coverage input shared by text, path masks and compiled drawing lists.
/// Clips and fills use the same Vello context, antialiasing and encoded colour meaning.
#[derive(Clone, Copy)]
pub enum PathCommand<'a> {
    Clip {path: &'a kurbo::BezPath, transform: kurbo::Affine},
    PopClip,
    Fill {path: &'a kurbo::BezPath, transform: kurbo::Affine, color: [u8;4], compose: Compose},
    Image {image:&'a CoverageImage, transform:kurbo::Affine, opacity:f32, compose:Compose},
    PushLayer {clip:Option<&'a kurbo::BezPath>,transform:kurbo::Affine,opacity:f32,blend:EncodedBlendMode},
    PopLayer,
}
pub fn rasterize_path_commands<'a>(
    width: u16, height: u16, commands: impl IntoIterator<Item=PathCommand<'a>>,
) -> vello_cpu::Pixmap {
    let mut context = vello_cpu::RenderContext::new(width, height);
    for command in commands {
        match command {
            PathCommand::Clip {path,transform} => {
                context.set_transform(transform); context.push_clip_path(path);
            }
            PathCommand::PopClip => context.pop_clip_path(),
            PathCommand::Fill {path,transform,color:rgba,compose} => {
                context.set_transform(transform);
                context.set_blend_mode(vello_cpu::peniko::BlendMode::new(vello_cpu::peniko::Mix::Normal,compose));
                context.set_paint(color::AlphaColor::<color::Srgb>::new(rgba.map(|v|f32::from(v)/255.0)));
                context.fill_path(path);
            }
            PathCommand::Image {image,transform,opacity,compose} => {
                use vello_cpu::{Image,ImageSource,peniko::ImageSampler};
                use kurbo::Shape as _;
                context.set_transform(transform);
                let bounds=kurbo::Rect::new(0.0,0.0,f64::from(image.width),f64::from(image.height));
                let blend=EncodedBlendMode::new(EncodedMix::Normal,compose);
                // Vello 0.1 rejects non-unit image sampler alpha (a Rayon panic
                // aborts the app). Use its existing layer compositor instead.
                // Bound Copy to the image's operation extent, including holes.
                // Only the layer clip supplies edge coverage: paint beyond it
                // so a fractional/rotated edge is not antialiased twice.
                if opacity != 1.0 {
                    context.push_layer(Some(&bounds.to_path(0.1)),Some(blend),Some(opacity),None,None);
                    context.set_blend_mode(EncodedBlendMode::default());
                } else {
                    context.set_blend_mode(blend);
                }
                context.set_paint(Image {image:ImageSource::Pixmap(image.pixmap.clone()),sampler:ImageSampler::default()});
                context.set_paint_transform(kurbo::Affine::IDENTITY);
                context.fill_rect(&if opacity != 1.0 {bounds.inflate(1.0,1.0)} else {bounds});
                if opacity != 1.0 {context.pop_layer();}
            }
            PathCommand::PushLayer {clip,transform,opacity,blend} => {
                context.set_transform(transform);
                context.push_layer(clip,Some(blend),Some(opacity),None,None);
            }
            PathCommand::PopLayer => context.pop_layer(),
        }
    }
    let mut image = vello_cpu::Pixmap::new(width, height);
    context.render(&mut image, &mut vello_cpu::Resources::new());
    image
}

pub(crate) struct VelloPen<'a> {
    pub(crate) path: &'a mut kurbo::BezPath,
    pub(crate) x_offset: f64,
}

impl skrifa::outline::OutlinePen for VelloPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to((x as f64 + self.x_offset, -y as f64));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to((x as f64 + self.x_offset, -y as f64));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.path.quad_to(
            (cx0 as f64 + self.x_offset, -cy0 as f64),
            (x as f64 + self.x_offset, -y as f64),
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.curve_to(
            (cx0 as f64 + self.x_offset, -cy0 as f64),
            (cx1 as f64 + self.x_offset, -cy1 as f64),
            (x as f64 + self.x_offset, -y as f64),
        );
    }

    fn close(&mut self) {
        self.path.close_path();
    }
}
