//! What the parameters of a material mean on a surface of a map or of a model.
//! Rules: `docs/formats/materials.md`, sections 5 to 11.

use std::collections::BTreeSet;

use headwater_formats::keyvalues::Value;
use headwater_formats::vmt::{self, Vmt};
use headwater_formats::{GamePath, printable};

use super::{Kind, Mask, Material, Normals, Outcome, Reflection, Screen, Second};

const SURF_SKY2D: u32 = 0x2;
const SURF_SKY: u32 = 0x4;
pub const SURF_WARP: u32 = 0x8;
const SURF_TRIGGER: u32 = 0x40;
const SURF_NODRAW: u32 = 0x80;
const SURF_HINT: u32 = 0x100;
const SURF_SKIP: u32 = 0x200;

// Choices of the engine, not facts about the game. All of them wait for a comparison with it.

/// Sources disagree on the default of `$alphatestreference`.
const DEFAULT_THRESHOLD: f32 = 0.5;
const WATER_OPACITY: f32 = 0.8;
/// For water without `$fogcolor`.
const WATER_COLOR: [f32; 3] = [0.02, 0.1, 0.12];
/// Whether the light of the map falls on `$fogcolor` is unknown.
const IS_WATER_LIT: bool = false;
const REFRACT_OPACITY: f32 = 0.2;
/// What `$mod2x` makes of the product of two textures. That it counts in linear light, and not on
/// the screen, is a guess.
const DOUBLED: f32 = 2.0;

/// How often `$detail` lies in one `$basetexture`.
const DEFAULT_DETAIL_SCALE: f32 = 4.0;

const WINDOW: Kind = Kind::Sky { is_flat: false };
const FLAT_WINDOW: Kind = Kind::Sky { is_flat: true };

/// Tool materials that are not drawn. Others in that folder are.
const HIDDEN_MATERIALS: &[(&str, Kind)] = &[
    ("toolsskybox", WINDOW),
    ("tools2dskybox", FLAT_WINDOW),
    ("toolsskybox2d", FLAT_WINDOW),
    ("toolsnodraw", Kind::NotDrawn),
    ("toolsclip", Kind::NotDrawn),
    ("toolsplayerclip", Kind::NotDrawn),
    ("toolsnpcclip", Kind::NotDrawn),
    ("toolsblockbullets", Kind::NotDrawn),
    ("toolstrigger", Kind::NotDrawn),
    ("toolsskip", Kind::NotDrawn),
    ("toolsareaportal", Kind::NotDrawn),
    ("toolsoccluder", Kind::NotDrawn),
    ("toolsblocklos", Kind::NotDrawn),
    ("toolsblocklight", Kind::NotDrawn),
    ("toolsblock_los", Kind::NotDrawn),
    ("toolsinvisible", Kind::NotDrawn),
    ("toolsinvisibleladder", Kind::NotDrawn),
    ("toolsorigin", Kind::NotDrawn),
    ("toolshint", Kind::NotDrawn),
    ("toolsfog", Kind::NotDrawn),
];

/// Parameters that hide a surface when they are on.
const HIDING_PARAMETERS: &[&str] = &[
    "$no_draw",
    "%compilenodraw",
    "%compileinvisible",
    "%compileclip",
    "%playerclip",
    "%compilenpcclip",
    "%compileplayercontrolclip",
    "%compiletrigger",
    "%compilehint",
    "%compileskip",
    "%compileorigin",
    "%compileladder",
];

/// Parameters that are used below or do not change the picture. The rest is reported.
const KNOWN_PARAMETERS: &[&str] = &[
    "$addself",
    "$additive",
    "$alpha",
    "$alphatest",
    "$alphatestreference",
    "$basealphaenvmapmask",
    "$basetexture",
    "$basetexture2",
    "$basetexturetransform",
    "$bumpframe",
    "$bumpframe2",
    "$bumpmap",
    "$bumpmap2",
    "$bumptransform",
    "$color",
    "$color2",
    "$decal",
    "$decalscale",
    "$detail",
    "$detailblendfactor",
    "$detailblendmode",
    "$detailscale",
    "$endfadesize",
    "$envmap",
    "$envmapcontrast",
    "$envmapmask",
    "$envmapsaturation",
    "$envmaptint",
    "$flashlightnolambert",
    "$fogcolor",
    "$fogend",
    "$fogstart",
    "$frame",
    "$frame2",
    "$halflambert",
    "$hdrbasetexture",
    "$hdrcompressedtexture",
    "$iris",
    "$maxsize",
    "$minsize",
    "$mod2x",
    "$model",
    "$no_draw",
    "$nocull",
    "$nodiffusebumplighting",
    "$nofog",
    "$normalmap",
    "$normalmapalphaenvmapmask",
    "$receiveflashlight",
    "$reflectamount",
    "$refractamount",
    "$overbrightfactor",
    "$refracttint",
    "$saturation",
    "$scroll1",
    "$scroll2",
    "$selfillum",
    "$selfillummask",
    "$selfillumtexture",
    "$selfillumtint",
    "$ssbump",
    "$startfadesize",
    "$surfaceprop",
    "$surfaceprop2",
    "$texture2",
    "$texture2transform",
    "$tint",
    "$translucent",
];

/// Flags of the map come before everything the material says.
pub fn kind_from_flags(flags: u32) -> Option<Kind> {
    if flags & SURF_SKY2D != 0 {
        Some(FLAT_WINDOW)
    } else if flags & SURF_SKY != 0 {
        Some(WINDOW)
    } else if flags & (SURF_TRIGGER | SURF_NODRAW | SURF_HINT | SURF_SKIP) != 0 {
        Some(Kind::NotDrawn)
    } else {
        None
    }
}

/// The kind of a material that is not drawn. Its name is enough if it has no usable file.
pub fn hidden_kind(vmt: Option<&Vmt>, path: &GamePath) -> Option<Kind> {
    let by_name = HIDDEN_MATERIALS.iter().find_map(|(name, kind)| {
        let file = format!("materials/tools/{name}.vmt");
        (path.lowercase() == file.as_bytes()).then_some(*kind)
    });
    let is_on = |name: &str| {
        let value = vmt.and_then(|vmt| vmt.value(name, vmt::flag).ok()?);
        value == Some(true)
    };
    if is_on("%compilesky") {
        // The name also tells which sky it shows.
        return Some(by_name.unwrap_or(WINDOW));
    }
    if HIDING_PARAMETERS.iter().any(|name| is_on(name)) {
        return Some(Kind::NotDrawn);
    }
    let is_unseen = vmt.is_some_and(|vmt| match Shader::new(&vmt.shader) {
        // Closes windows far away, which the engine leaves open.
        Shader::WindowImposter => true,
        // Shields that only show near the player, and pictures that are not drawn: black adds nothing.
        Shader::TwoTextures => {
            let is_black = |name: &str| is_drawn_by_game(name) && !is_of_camera(name);
            has_proxy(vmt, "playerproximity")
                || is_on("$additive") && vmt.text("$basetexture").is_some_and(is_black)
        }
        _ => false,
    });
    if is_unseen {
        return Some(Kind::NotDrawn);
    }
    by_name
}

/// Whether a texture is no file but a picture that the game makes while it runs.
fn is_drawn_by_game(texture: &str) -> bool {
    texture.trim().to_ascii_lowercase().starts_with("_rt_")
}

/// The one that the screens of a map show.
fn is_of_camera(texture: &str) -> bool {
    texture.trim().eq_ignore_ascii_case("_rt_camera")
}

/// What changes parameters while time goes by.
fn proxy<'a>(vmt: &'a Vmt, name: &'a str) -> Option<&'a Value> {
    proxies(vmt, name).next()
}

fn proxies<'a>(vmt: &'a Vmt, name: &'a str) -> impl Iterator<Item = &'a Value> {
    let all = vmt.pairs.iter().filter_map(|pair| match &pair.value {
        Value::Block(proxies) if pair.key.eq_ignore_ascii_case("proxies") => Some(proxies),
        _ => None,
    });
    let own = all
        .flatten()
        .filter(move |proxy| proxy.key.eq_ignore_ascii_case(name));
    own.map(|proxy| &proxy.value)
}

fn has_proxy(vmt: &Vmt, name: &str) -> bool {
    proxy(vmt, name).is_some()
}

/// The text of a key in a block.
fn text_in<'a>(block: Option<&'a Value>, name: &str) -> Option<&'a str> {
    let Some(Value::Block(pairs)) = block else {
        return None;
    };
    let pair = pairs
        .iter()
        .find(|pair| pair.key.eq_ignore_ascii_case(name))?;
    match &pair.value {
        Value::Text(text) => Some(text),
        Value::Block(_) => None,
    }
}

/// Water whose material cannot be read has to stay recognisable.
pub fn missing_water(name: String) -> Material {
    Material {
        color: WATER_COLOR,
        is_lit: IS_WATER_LIT,
        ..Material::plain(name, Outcome::Substituted, Kind::Water)
    }
}

/// A texture that a material asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub name: String,
    pub frame: u32,
    pub is_compressed_hdr: bool,
    /// For what moves. Otherwise only `frame` is kept.
    pub has_all_frames: bool,
}

/// The textures of a material by their purpose, see the fields of [`Material`] with these names.
#[derive(Default)]
pub struct Requests {
    pub base: Option<Request>,
    pub second: Option<Request>,
    pub normals: Option<Request>,
    pub second_normals: Option<Request>,
    pub detail: Option<Request>,
    /// For [`Mask::Texture`].
    pub mask: Option<Request>,
    pub waves: Option<Request>,
    /// What it reflects, if that is not simply the nearest cubemap.
    pub cube: Option<String>,
}

/// A material whose textures are not loaded yet.
pub struct Look {
    pub material: Material,
    pub requests: Requests,
    /// Set if the engine does not know how the shader draws.
    pub unknown_shader: Option<String>,
    pub ignored: BTreeSet<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Shader {
    Lightmapped,
    /// Two textures mixed by the alpha of a displacement.
    Transition,
    /// Known by name, but how it mixes its textures is not described.
    TwoTextureBlend,
    VertexLit,
    Eyes,
    Unlit,
    Water,
    Sky,
    Refract,
    /// The product of both without light.
    TwoTextures,
    /// The same for what a camera sees, with less color and a tint.
    Monitor,
    /// For stickers.
    DecalModulate,
    Modulate,
    /// For stickers: lit, mixed by alpha, and some parts glow.
    BlendedGlowing,
    WindowImposter,
    /// For lights in the air, for ropes and for particles: only their texture counts, how they are mixed with what
    /// is behind them depends on the thing.
    Plain,
    Unknown,
}

impl Shader {
    fn new(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        let endings = ["_hdr_dx9", "_dx90", "_dx9"];
        let name = endings
            .iter()
            .find_map(|ending| name.strip_suffix(ending))
            .unwrap_or(&name);
        match name {
            "lightmappedgeneric" => Self::Lightmapped,
            "worldvertextransition" => Self::Transition,
            "worldtwotextureblend" => Self::TwoTextureBlend,
            "vertexlitgeneric" | "teeth" => Self::VertexLit,
            "eyes" | "eyerefract" => Self::Eyes,
            "unlitgeneric" => Self::Unlit,
            "water" => Self::Water,
            "sky" => Self::Sky,
            "refract" => Self::Refract,
            "unlittwotexture" => Self::TwoTextures,
            "monitorscreen" => Self::Monitor,
            "decalmodulate" => Self::DecalModulate,
            "modulate" => Self::Modulate,
            "decalbasetimeslightmapalphablendselfillum" => Self::BlendedGlowing,
            "windowimposter" => Self::WindowImposter,
            "sprite" | "cable" | "spritecard" => Self::Plain,
            _ => Self::Unknown,
        }
    }

    /// Whether the description does not tell all about it.
    fn is_unsupported(self) -> bool {
        matches!(self, Self::TwoTextureBlend | Self::Unknown)
    }

    /// Whether normals change the light on it.
    fn has_normals(self) -> bool {
        matches!(self, Self::Lightmapped | Self::Transition | Self::VertexLit)
    }

    /// Whether it can reflect its surroundings.
    fn is_shiny(self) -> bool {
        self.has_normals() || self == Self::Unlit
    }
}

/// Reads values and collects what is wrong with them.
struct Reader<'a> {
    vmt: &'a Vmt,
    warnings: Vec<String>,
}

impl Reader<'_> {
    fn get<T>(&mut self, name: &str, read: fn(&str) -> Option<T>) -> Option<T> {
        self.vmt.value(name, read).unwrap_or_else(|reason| {
            self.warnings
                .push(format!("{reason}, the default is used instead"));
            None
        })
    }

    fn is_on(&mut self, name: &str) -> bool {
        self.get(name, vmt::flag).unwrap_or(false)
    }

    fn color(&mut self, name: &str) -> Option<[f32; 3]> {
        self.get(name, vmt::vector::<3>)
    }

    fn texture(&mut self, name: &str, frame: &str) -> Option<Request> {
        let texture = self.vmt.text(name).filter(|text| !text.trim().is_empty())?;
        let texture = texture.trim().to_owned();
        let whole = |text: &str| text.trim().parse().ok();
        Some(Request {
            name: texture,
            frame: self.get(frame, whole).unwrap_or(0),
            is_compressed_hdr: false,
            has_all_frames: false,
        })
    }
}

/// `is_model` tells what the material lies on.
pub fn interpret(name: String, vmt: &Vmt, is_model: bool) -> Look {
    let shader = Shader::new(&vmt.shader);
    let mut reader = Reader {
        vmt,
        warnings: Vec::new(),
    };
    let mut material = Material::plain(name, Outcome::Resolved, Kind::Opaque);
    material.is_two_sided = reader.is_on("$nocull");
    material.has_fog = !reader.is_on("$nofog");

    if shader == Shader::Water {
        material.kind = Kind::Water;
        material.opacity = WATER_OPACITY;
        material.is_lit = IS_WATER_LIT;
        material.color = reader.color("$fogcolor").unwrap_or_else(|| {
            let warning = "water without a usable $fogcolor gets a color of our own";
            reader.warnings.push(warning.to_owned());
            WATER_COLOR
        });
        let distances = ["$fogstart", "$fogend"].map(|name| reader.get(name, vmt::number));
        if let [Some(start), Some(end)] = distances {
            material.murk = Some([start, end]);
        }
        let requests = Requests {
            cube: add_reflection(&mut material, &mut reader),
            waves: add_waves(&mut material, &mut reader),
            ..Requests::default()
        };
        // Everything around is in it, whatever the file says about other shiny things.
        material.reflection = Some(Reflection::PLAIN);
        return finish(material, requests, reader);
    }

    material.opacity = reader.get("$alpha", vmt::number).unwrap_or(1.0);
    material.kind = transparency(&mut reader, material.opacity);
    let color = reader.color("$color");
    let factors = [
        color.unwrap_or([1.0; 3]),
        reader.color("$color2").unwrap_or([1.0; 3]),
    ];
    material.color = [0, 1, 2].map(|channel| factors[0][channel] * factors[1][channel]);
    if shader == Shader::Refract {
        material.kind = Kind::Transparent {
            uses_texture_alpha: false,
            is_additive: false,
        };
        material.opacity = REFRACT_OPACITY;
        material.color = reader.color("$refracttint").unwrap_or([1.0; 3]);
        return finish(material, Requests::default(), reader);
    }

    if shader == Shader::BlendedGlowing && material.kind == Kind::Opaque {
        material.kind = Kind::Transparent {
            uses_texture_alpha: true,
            is_additive: false,
        };
    }
    if matches!(shader, Shader::DecalModulate | Shader::Modulate) {
        let is_doubled = shader == Shader::DecalModulate || reader.is_on("$mod2x");
        material.kind = Kind::Modulated { is_doubled };
    }
    material.is_lit = !matches!(
        shader,
        Shader::Unlit
            | Shader::TwoTextures
            | Shader::Monitor
            | Shader::Sky
            | Shader::DecalModulate
            | Shader::Modulate
            | Shader::Plain
    );
    material.takes_beam = shader == Shader::Unlit && reader.is_on("$receiveflashlight");
    material.is_lit_evenly = reader.is_on("$flashlightnolambert");
    material.is_softly_lit = is_model && reader.is_on("$halflambert");
    material.is_in_mouth = reader.vmt.shader.to_ascii_lowercase().starts_with("teeth");
    if reader.vmt.text("$basetexturetransform").is_some() {
        material.transform = reader.get("$basetexturetransform", vmt::transform);
    }
    // This parameter means nothing for two textures.
    let glows = shader != Shader::TwoTextures && reader.is_on("$selfillum");
    if glows || shader == Shader::BlendedGlowing {
        material.glow = Some(reader.color("$selfillumtint").unwrap_or([1.0; 3]));
    }
    match shader {
        Shader::VertexLit | Shader::Eyes if !is_model => reader.warnings.push(format!(
            "{} is meant for models, the light of the map is used",
            vmt.shader
        )),
        Shader::Lightmapped | Shader::Transition if is_model => reader.warnings.push(format!(
            "{} is not meant for models, it is lit like any other",
            vmt.shader
        )),
        _ if shader.is_unsupported() => material.outcome = Outcome::Unsupported,
        _ => {}
    }

    let mut base = reader.texture("$basetexture", "$frame");
    if base.is_none() && shader == Shader::Sky {
        base = hdr_sky(&mut reader);
    }
    let has_white = base.is_some();
    if !has_white && shader == Shader::Eyes {
        base = reader.texture("$iris", "$frame");
        let warning = "there is no picture of the white of the eye, only the iris is shown";
        reader.warnings.push(warning.to_owned());
    }
    if shader == Shader::Monitor {
        material.color = reader.color("$tint").unwrap_or([1.0; 3]);
    }
    if base
        .take_if(|request| is_of_camera(&request.name))
        .is_some()
    {
        let screen = screen(&mut reader, material.color);
        material.screen = Some(screen);
    } else if let Some(request) = &base
        && is_drawn_by_game(&request.name)
    {
        let name = &request.name;
        let warning = format!("the picture {name} is not drawn, black is shown");
        reader.warnings.push(warning);
        material.outcome = Outcome::Unsupported;
        material.color = [0.0; 3];
        return finish(material, Requests::default(), reader);
    }
    let is_mirror = is_model && shader.is_shiny() && reader.texture("$envmap", "").is_some();
    let is_empty = base.is_none() && color.is_none() && material.screen.is_none();
    if is_empty && is_mirror {
        // Shards of glass, for example: all that is seen of them is what they reflect.
        material.color = [0.0; 3];
        material.is_mirror = true;
    } else if is_empty {
        // An unknown shader has been reported already.
        if material.outcome == Outcome::Resolved {
            let warning = "there is neither $basetexture nor $color";
            reader.warnings.push(warning.to_owned());
            material.outcome = Outcome::Substituted;
        }
        material = Material::checkerboard(material.name, material.outcome);
        return finish(material, Requests::default(), reader);
    }
    let mut requests = Requests {
        base,
        ..Requests::default()
    };
    if shader == Shader::Transition {
        requests.second = reader.texture("$basetexture2", "$frame2");
        if requests.second.is_none() {
            let warning = "there is no $basetexture2, only the first texture is shown";
            reader.warnings.push(warning.to_owned());
        }
    }
    let second = match shader {
        Shader::TwoTextures | Shader::Monitor => Some(("$texture2", Second::Multiplies)),
        Shader::Eyes if has_white => Some(("$iris", Second::Iris)),
        Shader::BlendedGlowing => Some(("$selfillumtexture", Second::GlowAlpha)),
        Shader::VertexLit if glows => Some(("$selfillummask", Second::GlowColor)),
        _ => None,
    };
    if let Some((name, does)) = second {
        requests.second = reader.texture(name, "");
        if requests.second.is_some() {
            material.second_does = does;
        } else if shader == Shader::BlendedGlowing {
            material.glow = None;
        }
    }
    if matches!(shader, Shader::TwoTextures | Shader::Monitor) {
        material.normal_transform = reader.get("$texture2transform", vmt::transform);
        if reader.is_on("$mod2x") {
            material.color = material.color.map(|value| DOUBLED * value);
        }
    }
    if shader.has_normals() && !reader.is_on("$nodiffusebumplighting") {
        add_normals(&mut material, &mut requests, &mut reader);
    }
    if shader.has_normals() || shader == Shader::Unlit {
        add_detail(&mut material, &mut requests, &mut reader);
    }
    if shader.is_shiny() {
        requests.cube = add_reflection(&mut material, &mut reader);
        let mask = reader.texture("$envmapmask", "");
        if let Some(reflection) = &mut material.reflection {
            // The first two name a texture that the material has anyway.
            if reader.is_on("$normalmapalphaenvmapmask") {
                reflection.mask = Mask::Normals;
            } else if reader.is_on("$basealphaenvmapmask") {
                reflection.mask = Mask::Base;
            } else if mask.is_some() {
                reflection.mask = Mask::Texture;
                requests.mask = mask;
            }
        }
        if matches!(material.reflection, Some(r) if r.mask == Mask::Normals)
            && requests.normals.is_none()
        {
            // shortcut: normals that only matter for reflections are not read, and without them
            // nothing tells which parts are shiny. 26 materials of Half-Life 2.
            material.reflection = None;
        }
    }
    finish(material, requests, reader)
}

/// Rules: section 10.2. Returns the name of what is reflected, `None` for the nearest cubemap.
fn add_reflection(material: &mut Material, reader: &mut Reader) -> Option<String> {
    let cube = reader.texture("$envmap", "")?.name;
    // Written as one number or as three, which are nearly always equal.
    let saturation = reader.color("$envmapsaturation");
    let saturation = saturation.map_or(1.0, |values| values.iter().sum::<f32>() / 3.0);
    material.reflection = Some(Reflection {
        cube: None,
        tint: reader.color("$envmaptint").unwrap_or([1.0; 3]),
        contrast: reader.get("$envmapcontrast", vmt::number).unwrap_or(0.0),
        saturation,
        mask: Mask::None,
    });
    (!cube.eq_ignore_ascii_case("env_cubemap")).then_some(cube)
}

/// `color` is what the material itself has.
fn screen(reader: &mut Reader, color: [f32; 3]) -> Screen {
    let vmt = reader.vmt;
    let number = |block, name| text_in(Some(block), name).and_then(vmt::number);
    let mut colors = color.map(|value| ([value; 2], 1.0));
    for block in proxies(vmt, "sine") {
        let result = text_in(Some(block), "resultvar").unwrap_or_default();
        let names = ["$color[0]", "$color[1]", "$color[2]"];
        let channel = names
            .iter()
            .position(|own| own.eq_ignore_ascii_case(result.trim()));
        if let Some(channel) = channel {
            let ends = [("sinemin", 0.0), ("sinemax", 1.0)];
            let ends = ends.map(|(name, usual)| number(block, name).unwrap_or(usual));
            colors[channel] = (ends, number(block, "sineperiod").unwrap_or(1.0));
        }
    }
    // Two ways to move the second texture: all of it along a direction, or one number of its place.
    let mut shift = [0.0; 2];
    if let Some(block) = proxy(vmt, "texturescroll") {
        let rate = number(block, "texturescrollrate").unwrap_or(0.0);
        let angle = number(block, "texturescrollangle").unwrap_or(0.0);
        let (up, along) = angle.to_radians().sin_cos();
        shift = [rate * along, rate * up];
    } else if let Some(block) = proxy(vmt, "linearramp") {
        let result = text_in(Some(block), "resultvar").unwrap_or_default();
        let axis = usize::from(result.trim().ends_with("[1]"));
        shift[axis] = number(block, "rate").unwrap_or(0.0);
    }
    Screen {
        colors,
        shift,
        saturation: reader.get("$saturation", vmt::number).unwrap_or(1.0),
    }
}

/// How the waves of water move: `docs/formats/materials.md`, 9.1.
fn add_waves(material: &mut Material, reader: &mut Reader) -> Option<Request> {
    let vmt = reader.vmt;
    let of = |block, name| text_in(proxy(vmt, block), name);
    let number = |block, name| of(block, name).and_then(vmt::number).unwrap_or(0.0);
    let animated = of("animatedtexture", "animatedtexturevar");
    if animated.is_none_or(|name| name.trim().eq_ignore_ascii_case("$normalmap")) {
        material.waves.rate = number("animatedtexture", "animatedtextureframerate").max(0.0);
    }
    let speed = number("texturescroll", "texturescrollrate");
    let angle = number("texturescroll", "texturescrollangle").to_radians();
    let mut layer = |name| {
        let shift = reader.get(name, vmt::vector::<3>);
        shift.map_or([0.0; 2], |[u, v, _]| [u, v])
    };
    let (second, third) = (layer("$scroll1"), layer("$scroll2"));
    material.waves.shifts = [[speed * angle.cos(), speed * angle.sin()], second, third];
    let mut amount = |name| reader.get(name, vmt::number).unwrap_or(0.0);
    material.waves.bends_mirrored = amount("$reflectamount");
    material.waves.bends_seen = amount("$refractamount");
    let picture = reader.texture("$normalmap", "$bumpframe");
    if picture.is_none() {
        let warning = "water without $normalmap has no waves";
        reader.warnings.push(warning.to_owned());
    }
    picture.map(|picture| Request {
        has_all_frames: material.waves.rate > 0.0,
        ..picture
    })
}

fn add_normals(material: &mut Material, requests: &mut Requests, reader: &mut Reader) {
    requests.normals = reader.texture("$bumpmap", "$bumpframe");
    if requests.normals.is_none() {
        return;
    }
    if reader.is_on("$ssbump") {
        material.normals_hold = Normals::Shares;
    }
    if requests.second.is_some() {
        requests.second_normals = reader.texture("$bumpmap2", "$bumpframe2");
    }
    material.normal_transform = reader.get("$bumptransform", vmt::transform);
}

fn add_detail(material: &mut Material, requests: &mut Requests, reader: &mut Reader) {
    // No source names a parameter for its frame.
    let Some(request) = reader.texture("$detail", "") else {
        return;
    };
    let mode = reader.get("$detailblendmode", vmt::number).unwrap_or(0.0);
    if mode != 0.0 {
        let warning = format!("$detailblendmode {mode} is unknown, $detail is not shown");
        reader.warnings.push(warning);
        return;
    }
    let scale = reader.get("$detailscale", vmt::number);
    let strength = reader.get("$detailblendfactor", vmt::number);
    material.detail_scale = scale.unwrap_or(DEFAULT_DETAIL_SCALE);
    material.detail_strength = strength.unwrap_or(1.0);
    requests.detail = Some(request);
}

fn finish(material: Material, requests: Requests, reader: Reader) -> Look {
    let shader = &reader.vmt.shader;
    let is_unknown = Shader::new(shader).is_unsupported();
    Look {
        material,
        requests,
        unknown_shader: is_unknown.then(|| printable(shader.as_bytes())),
        ignored: ignored(reader.vmt),
        warnings: reader.warnings,
    }
}

fn transparency(reader: &mut Reader, opacity: f32) -> Kind {
    let is_cutout = reader.is_on("$alphatest");
    let uses_texture_alpha = reader.is_on("$translucent");
    let is_additive = reader.is_on("$additive");
    if is_cutout {
        if uses_texture_alpha || is_additive {
            let warning = "$alphatest does not go with $translucent or $additive, it alone is used";
            reader.warnings.push(warning.to_owned());
        }
        let threshold = reader.get("$alphatestreference", vmt::number);
        return Kind::Cutout {
            threshold: threshold.unwrap_or(DEFAULT_THRESHOLD),
        };
    }
    if uses_texture_alpha || is_additive || opacity < 1.0 {
        return Kind::Transparent {
            uses_texture_alpha,
            is_additive,
        };
    }
    Kind::Opaque
}

/// The engine shows ordinary light, so HDR is only the way out when there is nothing else.
fn hdr_sky(reader: &mut Reader) -> Option<Request> {
    let plain = reader.texture("$hdrbasetexture", "$frame");
    let compressed = || {
        let request = reader.texture("$hdrcompressedtexture", "$frame")?;
        Some(Request {
            is_compressed_hdr: true,
            ..request
        })
    };
    let request = plain.or_else(compressed)?;
    let warning = "the sky has only an HDR texture, it is used";
    reader.warnings.push(warning.to_owned());
    Some(request)
}

/// Everything in the file that could change the picture but does not.
fn ignored(vmt: &Vmt) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for pair in &vmt.pairs {
        let name = printable(pair.key.to_ascii_lowercase().as_bytes());
        match &pair.value {
            Value::Text(_) => {
                if name.starts_with('$') && !KNOWN_PARAMETERS.contains(&name.as_str()) {
                    names.insert(name);
                }
            }
            Value::Block(proxies) if name == "proxies" => {
                let proxies = proxies.iter().map(|proxy| proxy.key.to_ascii_lowercase());
                // Water moves with these.
                let is_used =
                    |key: &String| matches!(key.as_str(), "animatedtexture" | "texturescroll");
                let is_water = Shader::new(&vmt.shader) == Shader::Water;
                let proxies = proxies.filter(|key| !(is_water && is_used(key)));
                names.extend(proxies.map(|key| format!("proxy {}", printable(key.as_bytes()))));
            }
            Value::Block(_) => {
                names.insert(format!("block {name}"));
            }
        }
    }
    names
}
