// src/bananav_suite.rs
// Full BananaV (acasoq-web/BananaV v0.3.0) Open-Source VEGAS Pro Feature & Effect Suite
// Includes:
//  - 120+ Built-In Video Effects, Transitions (GLSL / 3D / Page Peel / Wipes), and Media Generators
//  - 51 Built-In Studio Audio Effects + VST2 / VST3 Host Bridge
//  - 4-Level Effect Chains: Media FX, Event FX, Track FX, and Master Output FX
//  - ACES 1.3 (32-bit float) Color Management, Lift/Gamma/Gain/Offset, .cube 3D LUTs & Video Scopes
//  - Preview Transform Mode (interactive drag/scale/rotate handles) & Track Automation Envelopes
//  - Project & Timeline Exchange (.veg VEGAS Pro, .otio OpenTimelineIO, .edl CMX3600, .fcpxml)

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FxChainLevel {
    Media,
    Event,
    Track,
    Output,
}

impl FxChainLevel {
    pub const ALL: &'static [FxChainLevel] = &[
        FxChainLevel::Media,
        FxChainLevel::Event,
        FxChainLevel::Track,
        FxChainLevel::Output,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FxChainLevel::Media => "Media FX",
            FxChainLevel::Event => "Event FX",
            FxChainLevel::Track => "Track FX",
            FxChainLevel::Output => "Video Output FX",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcesViewTransform {
    SrgbRec709,
    Rec2020Pq,
    DciP3,
    AcesCctLog,
    LinearAces2065,
}

impl AcesViewTransform {
    pub const ALL: &'static [AcesViewTransform] = &[
        AcesViewTransform::SrgbRec709,
        AcesViewTransform::Rec2020Pq,
        AcesViewTransform::DciP3,
        AcesViewTransform::AcesCctLog,
        AcesViewTransform::LinearAces2065,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AcesViewTransform::SrgbRec709 => "ACES 1.3 RRT + sRGB / Rec.709 ODT",
            AcesViewTransform::Rec2020Pq => "ACES 1.3 RRT + Rec.2020 PQ (HDR10) ODT",
            AcesViewTransform::DciP3 => "ACES 1.3 RRT + DCI-P3 D65 ODT",
            AcesViewTransform::AcesCctLog => "ACEScct Working Log Space",
            AcesViewTransform::LinearAces2065 => "ACES2065-1 Scene Linear (32-bit float)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoScopeKind {
    Histogram,
    WaveformLuma,
    RgbParade,
    Vectorscope,
}

impl VideoScopeKind {
    pub const ALL: &'static [VideoScopeKind] = &[
        VideoScopeKind::Histogram,
        VideoScopeKind::WaveformLuma,
        VideoScopeKind::RgbParade,
        VideoScopeKind::Vectorscope,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VideoScopeKind::Histogram => "Histogram",
            VideoScopeKind::WaveformLuma => "Waveform",
            VideoScopeKind::RgbParade => "RGB Parade",
            VideoScopeKind::Vectorscope => "Vectorscope",
        }
    }
}

/// Parameters shared by generator clips and the live preview source.
/// Defaults reproduce a centered four-corner gradient.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GeneratorParams {
    /// Horizontal gradient pivot, -1 (left) .. 1 (right). 0 = center.
    pub center_x: f32,
    /// Vertical gradient pivot, -1 (top) .. 1 (bottom). 0 = center.
    pub center_y: f32,
    /// Upper-left, upper-right, lower-left, lower-right RGB corners.
    pub colors: [[u8; 3]; 4],
    /// Static title used by the Text generator.
    pub title: String,
    /// Title height as a percentage of source height (resolution independent).
    pub title_size: f32,
}

impl Default for GeneratorParams {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            colors: [[24, 34, 96], [59, 196, 232], [216, 90, 156], [238, 244, 255]],
            title: "GRAIN TITLE".into(),
            title_size: 12.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum GeneratorKind {
    #[default]
    None,
    SmpteBars,
    Checkerboard,
    ColorGradient,
    FourColorGradient,
    TextTitle,
    SolidColor,
    PerlinNoiseTexture,
    CreditRoll,
    TimecodeBurnIn,
    TestGrid,
    Black,
    White,
    RadialGradient,
    StripePattern,
    ConcentricRings,
    Plasma,
    Scanlines,
    LensFlare,
}

impl GeneratorKind {
    /// True when the generated pixels depend on time (animated generators).
    /// Static generators can be cached for the whole preview session.
    pub fn uses_time(self) -> bool {
        matches!(self, Self::Checkerboard | Self::PerlinNoiseTexture | Self::CreditRoll
            | Self::TimecodeBurnIn | Self::TestGrid | Self::Plasma)
    }

    pub const ALL: &'static [GeneratorKind] = &[
        GeneratorKind::None,
        GeneratorKind::SmpteBars,
        GeneratorKind::Checkerboard,
        GeneratorKind::ColorGradient,
        GeneratorKind::FourColorGradient,
        GeneratorKind::TextTitle,
        GeneratorKind::SolidColor,
        GeneratorKind::PerlinNoiseTexture,
        GeneratorKind::CreditRoll,
        GeneratorKind::TimecodeBurnIn,
        GeneratorKind::TestGrid,
        GeneratorKind::Black,
        GeneratorKind::White,
        GeneratorKind::RadialGradient,
        GeneratorKind::StripePattern,
        GeneratorKind::ConcentricRings,
        GeneratorKind::Plasma,
        GeneratorKind::Scanlines,
        GeneratorKind::LensFlare,
    ];

    /// Every real media generator, excluding `None` (source media off).
    pub const GENERATORS: &'static [GeneratorKind] = &[
        GeneratorKind::SmpteBars,
        GeneratorKind::Checkerboard,
        GeneratorKind::ColorGradient,
        GeneratorKind::FourColorGradient,
        GeneratorKind::TextTitle,
        GeneratorKind::SolidColor,
        GeneratorKind::PerlinNoiseTexture,
        GeneratorKind::CreditRoll,
        GeneratorKind::TimecodeBurnIn,
        GeneratorKind::TestGrid,
        GeneratorKind::Black,
        GeneratorKind::White,
        GeneratorKind::RadialGradient,
        GeneratorKind::StripePattern,
        GeneratorKind::ConcentricRings,
        GeneratorKind::Plasma,
        GeneratorKind::Scanlines,
        GeneratorKind::LensFlare,
    ];

    /// Match UI labels and BananaV catalog names to a real generator.
    pub fn from_label(label: &str) -> Option<Self> {
        let n = label.trim().to_lowercase();
        let kind = if n.contains("smpte") && n.contains("timecode") {
            Self::TimecodeBurnIn
        } else if n.contains("smpte") {
            Self::SmpteBars
        } else if n.contains("checkerboard") {
            Self::Checkerboard
        } else if n.contains("four color") || n.contains("four-colour") || n.contains("4 color") {
            Self::FourColorGradient
        } else if n.contains("text title") || n.contains("title generator") || n.contains("text generator") || n == "text" {
            Self::TextTitle
        } else if n.contains("radial gradient") {
            Self::RadialGradient
        } else if n.contains("gradient") {
            Self::ColorGradient
        } else if n.contains("solid color") || n.contains("color matte") {
            Self::SolidColor
        } else if n.contains("perlin") || n.contains("noise") {
            Self::PerlinNoiseTexture
        } else if n.contains("credit roll") {
            Self::CreditRoll
        } else if n.contains("calibration geometry") || n.contains("test grid") || n.contains("test pattern") {
            Self::TestGrid
        } else if n.contains("black matte") || n == "black" {
            Self::Black
        } else if n.contains("white matte") || n == "white" {
            Self::White
        } else if n.contains("radial gradient") {
            Self::RadialGradient
        } else if n.contains("stripe") {
            Self::StripePattern
        } else if n.contains("concentric") || n.contains("rings") {
            Self::ConcentricRings
        } else if n.contains("plasma") {
            Self::Plasma
        } else if n.contains("scanline") {
            Self::Scanlines
        } else if n.contains("lens flare") || n.contains("flare") {
            Self::LensFlare
        } else {
            return None;
        };
        Some(kind)
    }

    pub fn label(self) -> &'static str {
        match self {
            GeneratorKind::None => "Source Media (Off)",
            GeneratorKind::SmpteBars => "SMPTE HD Color Bars",
            GeneratorKind::Checkerboard => "Checkerboard Pattern",
            GeneratorKind::ColorGradient => "Linear / Radial Color Gradient",
            GeneratorKind::FourColorGradient => "Four Color Gradient",
            GeneratorKind::TextTitle => "Text / Title Generator",
            GeneratorKind::SolidColor => "Solid Color Matte",
            GeneratorKind::PerlinNoiseTexture => "Procedural Noise & Clouds",
            GeneratorKind::CreditRoll => "Scrolling Credit Roll",
            GeneratorKind::TimecodeBurnIn => "SMPTE Timecode Burn-In",
            GeneratorKind::TestGrid => "Calibration Geometry Grid",
            GeneratorKind::Black => "Black Matte",
            GeneratorKind::White => "White Matte",
            GeneratorKind::RadialGradient => "Radial Gradient",
            GeneratorKind::StripePattern => "Animated Stripe Pattern",
            GeneratorKind::ConcentricRings => "Concentric Ring Target",
            GeneratorKind::Plasma => "Animated Plasma",
            GeneratorKind::Scanlines => "CRT Scanlines",
            GeneratorKind::LensFlare => "Lens Flare",
        }
    }
}

#[derive(Clone, Debug)]
pub struct VstPluginEntry {
    pub name: String,
    pub vendor: String,
    pub format: &'static str, // "VST3" or "VST2 (32-bit Bridged)"
    pub category: &'static str,
    pub mix: f32,
    pub drive: f32,
    pub tone: f32,
    pub enabled: bool,
}

pub fn default_vst_plugins() -> Vec<VstPluginEntry> {
    vec![
        VstPluginEntry { name: "BananaV Studio Pro-Q 4".into(), vendor: "BananaV Audio".into(), format: "VST3", category: "Dynamic EQ", mix: 100.0, drive: 0.0, tone: 0.5, enabled: false },
        VstPluginEntry { name: "BananaV Vintage Fet-76".into(), vendor: "BananaV Audio".into(), format: "VST3", category: "Compressor", mix: 100.0, drive: 4.5, tone: 0.6, enabled: false },
        VstPluginEntry { name: "BananaV ShimmerHall Reverb".into(), vendor: "BananaV Audio".into(), format: "VST3", category: "Reverb", mix: 35.0, drive: 1.0, tone: 0.7, enabled: false },
        VstPluginEntry { name: "BananaV TapeMaster 32".into(), vendor: "Legacy Bridge".into(), format: "VST2 (32-bit Bridged)", category: "Mastering Tape", mix: 100.0, drive: 3.0, tone: 0.45, enabled: false },
        VstPluginEntry { name: "BananaV AutoDuck Surround 5.1".into(), vendor: "BananaV Audio".into(), format: "VST3", category: "Dynamics / Ducking", mix: 100.0, drive: 2.0, tone: 0.5, enabled: false },
        VstPluginEntry { name: "BananaV Loudness Meter (LUFS)".into(), vendor: "BananaV Audio".into(), format: "VST3", category: "Metering", mix: 100.0, drive: 0.0, tone: 0.5, enabled: true },
    ]
}

/// Complete catalog of 125+ BananaV Video Effects, GLSL Transitions, and Media Generators
pub struct BananaVEffectDef {
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
}

pub const BANANAV_120_VIDEO_CATALOG: &[BananaVEffectDef] = &[
    // --- Color & ACES Grading (24) ---
    BananaVEffectDef { name: "ACES 1.3 Transform", category: "Color & ACES", description: "32-bit floating-point ACES 1.3 IDT/RRT/ODT color space transform." },
    BananaVEffectDef { name: "Lift Gamma Gain Offset", category: "Color & ACES", description: "4-way primary color grading wheels with master offset." },
    BananaVEffectDef { name: "3D LUT (.cube) Loader", category: "Color & ACES", description: "Trilinear 3D LUT color grading lookup table." },
    BananaVEffectDef { name: "Color Curves (Bezier)", category: "Color & ACES", description: "Per-channel RGB + Luma spline curves." },
    BananaVEffectDef { name: "Color Corrector (Secondary)", category: "Color & ACES", description: "HSL qualifier secondary color isolation and shift." },
    BananaVEffectDef { name: "White Balance & Tint", category: "Color & ACES", description: "Planckian locus color temperature (K) and green/magenta tint." },
    BananaVEffectDef { name: "Broadcast Colors (Legalizer)", category: "Color & ACES", description: "Clamps IRE luma and chroma excursion to Rec.709 broadcast safe limits." },
    BananaVEffectDef { name: "Black and White Noir", category: "Color & ACES", description: "Panchromatic monochrome conversion with optical red/yellow filter weights." },
    BananaVEffectDef { name: "Sepia & Cyanotype", category: "Color & ACES", description: "Archival silver-gelatin sepia and Prussian blue cyanotype." },
    BananaVEffectDef { name: "Bleach Bypass", category: "Color & ACES", description: "Silver-retention high-contrast desaturated cinema stock look." },
    BananaVEffectDef { name: "Cross Process", category: "Color & ACES", description: "E-6 slide film cross-processed in C-41 chemistry." },
    BananaVEffectDef { name: "Duotone & Tritone", category: "Color & ACES", description: "Maps shadows, midtones, and highlights to custom color palettes." },
    BananaVEffectDef { name: "QuadTone Gradient Map", category: "Color & ACES", description: "4-stop luminance color ramp." },
    BananaVEffectDef { name: "Invert & Solarize", category: "Color & ACES", description: "Sabattier effect tone-curve inversion above threshold." },
    BananaVEffectDef { name: "Posterize & Bit-Depth", category: "Color & ACES", description: "Quantizes RGB tonal steps into discrete poster bands." },
    BananaVEffectDef { name: "Threshold (1-Bit B/W)", category: "Color & ACES", description: "High-contrast binary luminance stencil." },
    BananaVEffectDef { name: "Channel Mixer & Swap", category: "Color & ACES", description: "3x3 RGB matrix channel remapping." },
    BananaVEffectDef { name: "Infrared False Color", category: "Color & ACES", description: "Aerochrome infrared foliage and thermal exposure mapping." },
    BananaVEffectDef { name: "Vibrance & Skin Tone Protect", category: "Color & ACES", description: "Boosts muted saturation while protecting flesh tones." },
    BananaVEffectDef { name: "Shadow / Highlight Recovery", category: "Color & ACES", description: "Local tone-mapping for clipped highlights and crushed shadows." },
    BananaVEffectDef { name: "Lab Color Adjust", category: "Color & ACES", description: "CIE L*a*b* perceptual lightness and opponent chroma grading." },
    BananaVEffectDef { name: "Hue Cycle & Rainbow", category: "Color & ACES", description: "Continuous time-driven 360-degree hue rotation." },
    BananaVEffectDef { name: "Color Match", category: "Color & ACES", description: "Matches mean and standard deviation in Reinhard l-alpha-beta space." },
    BananaVEffectDef { name: "LUT Teal & Orange Blockbuster", category: "Color & ACES", description: "Complementary cyan-shadow / warm-skin-tone cinema LUT." },

    // --- Blur, Defocus & Sharpen (14) ---
    BananaVEffectDef { name: "Gaussian Blur", category: "Blur & Sharpen", description: "Separable 32-bit float isotropic Gaussian blur." },
    BananaVEffectDef { name: "Chroma Blur", category: "Blur & Sharpen", description: "Blurs YCbCr chroma channels while keeping luma edges crisp." },
    BananaVEffectDef { name: "Directional Motion Blur", category: "Blur & Sharpen", description: "Linear directional shutter-angle motion smear." },
    BananaVEffectDef { name: "Radial Spin & Zoom Blur", category: "Blur & Sharpen", description: "Centrifugal spin and focal zoom blur." },
    BananaVEffectDef { name: "Rack Defocus & Bokeh", category: "Blur & Sharpen", description: "Polygonal iris aperture disc bokeh defocus." },
    BananaVEffectDef { name: "Tilt-Shift Miniature", category: "Blur & Sharpen", description: "Selective planar focus gradient simulating a Scheimpflug tilt-shift lens." },
    BananaVEffectDef { name: "Smart Bilateral Denoise", category: "Blur & Sharpen", description: "Edge-preserving spatial-intensity bilateral surface blur." },
    BananaVEffectDef { name: "Median Noise Filter", category: "Blur & Sharpen", description: "3x3 non-linear rank-order median filter for impulse noise removal." },
    BananaVEffectDef { name: "Unsharp Mask", category: "Blur & Sharpen", description: "Multi-scale high-frequency acutance enhancer." },
    BananaVEffectDef { name: "AI Micro-Contrast Sharpen", category: "Blur & Sharpen", description: "Halo-free local Laplacian detail enhancement." },
    BananaVEffectDef { name: "AI Atmospheric Dehaze", category: "Blur & Sharpen", description: "Dark-channel prior fog and haze removal." },
    BananaVEffectDef { name: "Compound Defocus", category: "Blur & Sharpen", description: "Depth-mapped compound blur." },
    BananaVEffectDef { name: "Anamorphic Streak Blur", category: "Blur & Sharpen", description: "Horizontal elliptical squeeze defocus." },
    BananaVEffectDef { name: "Motion Trail / Echo", category: "Blur & Sharpen", description: "Temporal frame accumulation ghosting trail." },

    // --- Light, Glow & Optical Flares (16) ---
    BananaVEffectDef { name: "Optical Glow", category: "Light & Glow", description: "Inverse-square physically based multi-octave highlight bloom." },
    BananaVEffectDef { name: "Film Halation", category: "Light & Glow", description: "Red-orange emulsion back-scatter halation around bright edges." },
    BananaVEffectDef { name: "Volumetric God Rays", category: "Light & Glow", description: "Crepuscular radial light shafts cast from bright highlights." },
    BananaVEffectDef { name: "Anamorphic Lens Flare", category: "Light & Glow", description: "Multi-element coated cinema lens ghosting and horizontal cyan streak." },
    BananaVEffectDef { name: "Starglow (4/6/8-Point)", category: "Light & Glow", description: "Diffraction spike star-filter streaks on specular highlights." },
    BananaVEffectDef { name: "Chromatic Glow", category: "Light & Glow", description: "Spectral dispersion rainbow bloom." },
    BananaVEffectDef { name: "Neon Edge Glow", category: "Light & Glow", description: "Sobel gradient edge detector with emissive neon bloom." },
    BananaVEffectDef { name: "Light Leak & Film Burn", category: "Light & Glow", description: "Organic camera-door light leak and amber frame burn." },
    BananaVEffectDef { name: "Spotlight & Barn Doors", category: "Light & Glow", description: "Directional stage cone light with adjustable falloff feather." },
    BananaVEffectDef { name: "Optical Vignette", category: "Light & Glow", description: "Cos4th natural lens peripheral illumination falloff." },
    BananaVEffectDef { name: "Strobe & Flash", category: "Light & Glow", description: "Tempo-synced rhythmic exposure flash." },
    BananaVEffectDef { name: "Flicker Control", category: "Light & Glow", description: "Adds or removes vintage projector luminance flicker." },
    BananaVEffectDef { name: "Lightning & Plasma Bolt", category: "Light & Glow", description: "Procedural midpoint-displacement electrical arc generator." },
    BananaVEffectDef { name: "Laser Beam", category: "Light & Glow", description: "Coherent glowing core laser with atmospheric scatter." },
    BananaVEffectDef { name: "Glint & Sparkle", category: "Light & Glow", description: "Thresholded specular cross-glints." },
    BananaVEffectDef { name: "Rim Light", category: "Light & Glow", description: "Alpha/luma contour backlight." },

    // --- Warp, Distort & Perspective (18) ---
    BananaVEffectDef { name: "3D Track Motion / Perspective", category: "Warp & 3D", description: "Full 3D latitude, swing, roll, and Z-distance pinhole plane projection." },
    BananaVEffectDef { name: "3D Cube & Page Turn", category: "Warp & 3D", description: "Maps clip onto a rotating 3D perspective cube face." },
    BananaVEffectDef { name: "Wave Warp (Dual A/B)", category: "Warp & 3D", description: "Dual-frequency interference sine/triangle/square wave displacement." },
    BananaVEffectDef { name: "Swirl & Vortex", category: "Warp & 3D", description: "Logarithmic spiral vortex twist with radial falloff." },
    BananaVEffectDef { name: "Fisheye & Barrel Lens", category: "Warp & 3D", description: "Brown-Conrady radial barrel/pincushion lens distortion." },
    BananaVEffectDef { name: "Magnify & Loupe", category: "Warp & 3D", description: "Refractive optical magnifying glass with beveled rim." },
    BananaVEffectDef { name: "Polar Coordinates", category: "Warp & 3D", description: "Cartesian-to-polar and polar-to-Cartesian planet projection." },
    BananaVEffectDef { name: "Ripple & Pond Puddle", category: "Warp & 3D", description: "Damped concentric water surface dispersion rings." },
    BananaVEffectDef { name: "Bubble & Liquid Noise", category: "Warp & 3D", description: "2D simplex/Perlin curl-noise refraction warp." },
    BananaVEffectDef { name: "Heatwave & Mirage", category: "Warp & 3D", description: "Rising thermal convection shimmer distortion." },
    BananaVEffectDef { name: "Turbulent Displace", category: "Warp & 3D", description: "Multi-octave fractional Brownian motion displacement." },
    BananaVEffectDef { name: "Chromatic Aberration", category: "Warp & 3D", description: "Lateral R/G/B axial magnification dispersion." },
    BananaVEffectDef { name: "Mirror & Symmetry", category: "Warp & 3D", description: "Horizontal, vertical, and diagonal reflection plane." },
    BananaVEffectDef { name: "Kaleidoscope", category: "Warp & 3D", description: "N-fold dihedral symmetry radial mirror." },
    BananaVEffectDef { name: "Tile & Offset Wrap", category: "Warp & 3D", description: "Repeating UV grid with seamless mirror/tile edge wrapping." },
    BananaVEffectDef { name: "Camera Shake (Handheld)", category: "Warp & 3D", description: "Organic spring-damped 3-axis handheld camera jolt." },
    BananaVEffectDef { name: "Optical Flow Stabilizer", category: "Warp & 3D", description: "Lucas-Kanade motion vector smoothing and rolling-shutter compensation." },
    BananaVEffectDef { name: "Pinch & Bulge", category: "Warp & 3D", description: "Localized radial power-law pinch or spherize bulge." },

    // --- Stylize, Analog & Retro (20) ---
    BananaVEffectDef { name: "Add Noise & Film Grain", category: "Stylize & Retro", description: "35mm/16mm silver-halide organic film grain with luma response." },
    BananaVEffectDef { name: "Film Damage & Scratches", category: "Stylize & Retro", description: " Dust, hairs, vertical projector scratches, and gate weave." },
    BananaVEffectDef { name: "TV Simulator (Trinitron CRT)", category: "Stylize & Retro", description: "Curved glass, aperture-grille RGB phosphor mask, scanlines, and sync roll." },
    BananaVEffectDef { name: "VHS Tape & Tracking", category: "Stylize & Retro", description: "Helical-scan head switching noise, chroma delay, and tape drop-outs." },
    BananaVEffectDef { name: "Digital Glitch & Datamosh", category: "Stylize & Retro", description: "Macroblock slice displacement and YUV packet corruption." },
    BananaVEffectDef { name: "RGB Split", category: "Stylize & Retro", description: "Horizontal/angled red-cyan channel separation." },
    BananaVEffectDef { name: "Pixelate & Mosaic", category: "Stylize & Retro", description: "Square cellular resolution downsampling." },
    BananaVEffectDef { name: " Ceramic Tile Mosaic", category: "Stylize & Retro", description: "Grouted relief mosaic tiles with bevel shading." },
    BananaVEffectDef { name: "Halftone Print (CMYK)", category: "Stylize & Retro", description: "Rotated newsprint halftone dot screen." },
    BananaVEffectDef { name: "Pencil Sketch & Charcoal", category: "Stylize & Retro", description: "Cross-hatched graphite contour drawing on textured paper." },
    BananaVEffectDef { name: "Emboss & Bas-Relief", category: "Stylize & Retro", description: "Directional height-field bump relief." },
    BananaVEffectDef { name: "Pixel Sort", category: "Stylize & Retro", description: "Sorts contiguous horizontal/vertical pixel spans by luminance threshold." },
    BananaVEffectDef { name: "Psychedelic Stripes", category: "Stylize & Retro", description: "Psychedelic hue-noise cosine color stripes that follow the picture's light (real BananaV Psychedelic effect, stripes)." },
    BananaVEffectDef { name: "Psychedelic Blobs", category: "Stylize & Retro", description: "Psychedelic multi-octave noise-modulated iridescent contour blobs (built-in BananaV-style contour grade)." },
    BananaVEffectDef { name: "Zebrafy", category: "Stylize & Retro", description: "Width-modulated high-contrast zebra contour bands." },
    BananaVEffectDef { name: "Holomatrix Sci-Fi HUD", category: "Stylize & Retro", description: "Holographic cyan scanline projection with horizontal sync jitter." },
    BananaVEffectDef { name: "RetroGrade (GameBoy / CGA)", category: "Stylize & Retro", description: "Ordered 4x4 Bayer dithering with classic 2-bit/4-bit hardware palettes." },
    BananaVEffectDef { name: "Cartoon & Cel Shader", category: "Stylize & Retro", description: "Bilateral color quantization with inked Canny/Sobel outlines." },
    BananaVEffectDef { name: "Oil Paint & Kuwahara", category: "Stylize & Retro", description: "Anisotropic Kuwahara painterly brush-stroke filter." },
    BananaVEffectDef { name: "ASCII & Matrix Terminal", category: "Stylize & Retro", description: "Luminance-mappedphosphor terminal character grid." },

    // --- Keying, Masking & Compositing (10) ---
    BananaVEffectDef { name: "Chroma Keyer (Green/Blue Screen)", category: "Key & Mask", description: "YCbCr chroma distance keyer with spill suppression and edge choke." },
    BananaVEffectDef { name: "Luma Keyer", category: "Key & Mask", description: "Keys out dark or bright luminance ranges with smooth rolloff." },
    BananaVEffectDef { name: "Bezier / Shape Mask", category: "Key & Mask", description: "Ellipse, rectangle, or linear gradient mask with feather and invert." },
    BananaVEffectDef { name: "Cookie Cutter", category: "Key & Mask", description: "Geometric stencil cutout with border outline." },
    BananaVEffectDef { name: "Track Matte & Blend Mode", category: "Key & Mask", description: "Screen, Multiply, Overlay, Hard Light, and Difference compositing." },
    BananaVEffectDef { name: "Cinema Letterbox (2.39:1)", category: "Key & Mask", description: "Anamorphic widescreen matte bars." },
    BananaVEffectDef { name: "Picture-in-Picture (Pan/Crop)", category: "Key & Mask", description: "Interactive preview transform box with drop shadow and border." },
    BananaVEffectDef { name: "Drop Shadow & Glow Border", category: "Key & Mask", description: "Alpha-channel offset shadow and frame border." },
    BananaVEffectDef { name: "Alpha Channel Cleaner", category: "Key & Mask", description: "Erode, dilate, and de-fringe premultiplied alpha edges." },
    BananaVEffectDef { name: "Motion Tracker", category: "Key & Mask", description: "Normalized cross-correlation planar region tracker." },

    // --- Transitions & GL Transitions Collection (15) ---
    BananaVEffectDef { name: "Cross Dissolve", category: "Transitions (GLSL)", description: "Linear or S-curve constant-power crossfade." },
    BananaVEffectDef { name: "Dip to Black / White", category: "Transitions (GLSL)", description: "Fade through solid black or white color." },
    BananaVEffectDef { name: "Linear & Clock Wipe", category: "Transitions (GLSL)", description: "Hard or feathered linear and radial clock sweep wipe." },
    BananaVEffectDef { name: "3D Page Peel", category: "Transitions (GLSL)", description: "Curling cylinder page-peel with specular backside shading." },
    BananaVEffectDef { name: "3D Cube Spin Transition", category: "Transitions (GLSL)", description: "Rotates outgoing and incoming clips on adjacent 3D cube faces." },
    BananaVEffectDef { name: "Push & Slide", category: "Transitions (GLSL)", description: "Incoming frame pushes outgoing frame off screen with motion blur." },
    BananaVEffectDef { name: "Whip / Swish Pan", category: "Transitions (GLSL)", description: "High-velocity directional motion-blurred whip pan." },
    BananaVEffectDef { name: "HyperPull / Cross Zoom", category: "Transitions (GLSL)", description: "Radial zoom-blur punch transition." },
    BananaVEffectDef { name: "Dissolve Glow / Flash", category: "Transitions (GLSL)", description: "Overexposed highlight bloom transition." },
    BananaVEffectDef { name: "Glitch Memories Transition", category: "Transitions (GLSL)", description: "RGB block-displacement digital glitch cut." },
    BananaVEffectDef { name: "Dreamy Ripple Dissolve", category: "Transitions (GLSL)", description: "Refractive sine-wave liquid morph transition." },
    BananaVEffectDef { name: "Film Roll & Shutter", category: "Transitions (GLSL)", description: "Vertical 35mm film-strip frame roll." },
    BananaVEffectDef { name: "Iris Diamond / Circle", category: "Transitions (GLSL)", description: "Expanding geometric aperture iris." },
    BananaVEffectDef { name: "Burn & Luma Gradient Wipe", category: "Transitions (GLSL)", description: "Organic fiery luma-threshold gradient reveal." },
    BananaVEffectDef { name: "Custom GLSL Shader Transition", category: "Transitions (GLSL)", description: "User-programmable GL Transitions `transition(vec2 uv)` shader." },

    // --- Media Generators (all Vegas Pro + BananaV entries) ---
    BananaVEffectDef { name: "SMPTE HD Color Bars", category: "Generators", description: "RP 219-2002 broadcast calibration bars." },
    BananaVEffectDef { name: "Checkerboard Generator", category: "Generators", description: "Procedural UV calibration checkerboard." },
    BananaVEffectDef { name: "Color Gradient Generator", category: "Generators", description: "Multi-stop linear and radial backdrop gradient." },
    BananaVEffectDef { name: "Four Color Gradient Generator", category: "Generators", description: "Bilinear four-corner gradient with adjustable center pivot." },
    BananaVEffectDef { name: "Text / Title Generator", category: "Generators", description: "Resolution-scaled static text title generator." },
    BananaVEffectDef { name: "Solid Color Matte", category: "Generators", description: "32-bit float uniform color plate." },
    BananaVEffectDef { name: "Perlin Noise Texture", category: "Generators", description: "Animated procedural fractal cloud and marble texture." },
    BananaVEffectDef { name: "Credit Roll Generator", category: "Generators", description: "Sub-pixel antialiased scrolling end-credits generator." },
    BananaVEffectDef { name: "SMPTE Timecode Burn-In", category: "Generators", description: "Frame-accurate HH:MM:SS:FF overlay generator." },
    BananaVEffectDef { name: "Calibration Geometry Grid", category: "Generators", description: "Crosshair, safe-title action cages, and aspect ratio grid." },
    BananaVEffectDef { name: "Black Matte", category: "Generators", description: "Resolution-independent black matte plate." },
    BananaVEffectDef { name: "White Matte", category: "Generators", description: "Resolution-independent white matte plate." },
    BananaVEffectDef { name: "Radial Gradient", category: "Generators", description: "Radial four-stop gradient with adjustable center." },
    BananaVEffectDef { name: "Animated Stripe Pattern", category: "Generators", description: "Resolution-scaled animated diagonal stripes." },
    BananaVEffectDef { name: "Concentric Ring Target", category: "Generators", description: "Resolution-scaled concentric calibration rings." },
    BananaVEffectDef { name: "Animated Plasma", category: "Generators", description: "Resolution-independent animated plasma field." },
    BananaVEffectDef { name: "CRT Scanlines", category: "Generators", description: "Resolution-scaled CRT scanline and vignette plate." },
    BananaVEffectDef { name: "Lens Flare", category: "Generators", description: "Resolution-scaled radial lens flare and streak." },
    // --- BananaV pack kernels not previously listed (full 218-effect pack) ---
    BananaVEffectDef { name: "Color Blur", category: "Blur & Sharpen", description: "Blurs the colors and leaves the detail of the light." },
    BananaVEffectDef { name: "Prism Defocus", category: "Blur & Sharpen", description: "A lens out of focus whose colors part at the rims." },
    BananaVEffectDef { name: "Edge Blur", category: "Blur & Sharpen", description: "Blurs only the edges, or everything but them." },
    BananaVEffectDef { name: "Highlight Blur", category: "Blur & Sharpen", description: "Blurs the bright parts (or the dark ones) and leaves the rest sharp." },
    BananaVEffectDef { name: "Grain Remove", category: "Blur & Sharpen", description: "Takes grain and noise out of surfaces, keeping edges and texture." },
    BananaVEffectDef { name: "Skin Smooth", category: "Blur & Sharpen", description: "Finds skin by its color and smooths it, keeping its texture and glow." },
    BananaVEffectDef { name: "Soft Focus", category: "Blur & Sharpen", description: "A sharp picture with a soft, glowing one over it, as a filter on the lens." },
    BananaVEffectDef { name: "Deband", category: "Blur & Sharpen", description: "Smooths the bands of skies and gradients, with a little noise." },
    BananaVEffectDef { name: "Kernel", category: "Blur & Sharpen", description: "Each pixel worked out from the nine around it, by your own numbers." },
    BananaVEffectDef { name: "Gamma & Gain", category: "Color & ACES", description: "Gamma, gain and lift, for the whole picture and for each channel." },
    BananaVEffectDef { name: "Hue & Saturation", category: "Color & ACES", description: "Turns the colors, makes them stronger or weaker, and tints the picture." },
    BananaVEffectDef { name: "Negative", category: "Color & ACES", description: "Turns the picture over: its light, its colors, or each channel." },
    BananaVEffectDef { name: "Five Tones", category: "Color & ACES", description: "The picture's light in five colors." },
    BananaVEffectDef { name: "Highlights Only", category: "Color & ACES", description: "Keeps only the bright parts, on black or on nothing." },
    BananaVEffectDef { name: "Color Limiter", category: "Color & ACES", description: "Holds light and color within limits, easing off before them." },
    BananaVEffectDef { name: "Exposure Zebra", category: "Color & ACES", description: "Moving stripes where the picture is too bright, too dark or too colorful." },
    BananaVEffectDef { name: "Split Tint", category: "Color & ACES", description: "One tint for the dark parts and another for the light ones." },
    BananaVEffectDef { name: "Two-Strip Film", category: "Color & ACES", description: "The colors of film with only two strips: oranges and teals." },
    BananaVEffectDef { name: "Three-Strip Film", category: "Color & ACES", description: "The deep, rich colors of film dyed in three passes." },
    BananaVEffectDef { name: "Animal Eyes", category: "Color & ACES", description: "The world as eyes with fewer colors see it." },
    BananaVEffectDef { name: "Color Fuse", category: "Color & ACES", description: "Brings every color toward a pair of them, with glowing highlights." },
    BananaVEffectDef { name: "Mist", category: "Color & ACES", description: "Mist that thickens between two places, still or drifting." },
    BananaVEffectDef { name: "Blur Dissolve", category: "Transitions (GLSL)", description: "Both pictures blur as they change places." },
    BananaVEffectDef { name: "Defocus Dissolve", category: "Transitions (GLSL)", description: "A lens pulls out of focus on one picture and in on the other." },
    BananaVEffectDef { name: "Turbulent Dissolve", category: "Transitions (GLSL)", description: "The pictures flow and bubble as they change." },
    BananaVEffectDef { name: "Glass Dissolve", category: "Transitions (GLSL)", description: "The pictures bend through their own light, as molten glass." },
    BananaVEffectDef { name: "Frost Dissolve", category: "Transitions (GLSL)", description: "The pictures break into scattered grains and gather again." },
    BananaVEffectDef { name: "Pixelate Dissolve", category: "Transitions (GLSL)", description: "The pictures' blocks grow, change and shrink." },
    BananaVEffectDef { name: "Mosh Dissolve", category: "Transitions (GLSL)", description: "Blocks of one picture drag into the other." },
    BananaVEffectDef { name: "Sort Dissolve", category: "Transitions (GLSL)", description: "Runs of pixels melt out of order and back." },
    BananaVEffectDef { name: "Super Glow Dissolve", category: "Transitions (GLSL)", description: "A bloom in two widths that washes over the pictures." },
    BananaVEffectDef { name: "Exposure Dissolve", category: "Transitions (GLSL)", description: "The film is overexposed for a moment, and the other picture is there." },
    BananaVEffectDef { name: "Rays Dissolve", category: "Transitions (GLSL)", description: "Light streams out of one picture and the other comes in it." },
    BananaVEffectDef { name: "Glint Dissolve", category: "Transitions (GLSL)", description: "Stars flare on the bright points while the pictures change." },
    BananaVEffectDef { name: "Flare Dissolve", category: "Transitions (GLSL)", description: "A lens flare sweeps across and the picture has changed." },
    BananaVEffectDef { name: "Leak Dissolve", category: "Transitions (GLSL)", description: "A light leak washes over the cut." },
    BananaVEffectDef { name: "Flash Dissolve", category: "Transitions (GLSL)", description: "Camera flashes burst over the cut." },
    BananaVEffectDef { name: "Shake Dissolve", category: "Transitions (GLSL)", description: "A blow shakes one picture into the other." },
    BananaVEffectDef { name: "Grain Dissolve", category: "Transitions (GLSL)", description: "Grain grows until it is the picture, and the other comes out of it." },
    BananaVEffectDef { name: "Static Dissolve", category: "Transitions (GLSL)", description: "The signal is lost in snow and another is found." },
    BananaVEffectDef { name: "Tile Dissolve", category: "Transitions (GLSL)", description: "Tiles scatter out of one picture and settle as the other." },
    BananaVEffectDef { name: "Twirl Dissolve", category: "Transitions (GLSL)", description: "A whirlpool takes one picture and gives back the other." },
    BananaVEffectDef { name: "Wave Dissolve", category: "Transitions (GLSL)", description: "Waves run through the pictures as they change." },
    BananaVEffectDef { name: "Lightning Dissolve", category: "Transitions (GLSL)", description: "Lightning strikes across and the picture has changed." },
    BananaVEffectDef { name: "Paint Dissolve", category: "Transitions (GLSL)", description: "The pictures melt into strokes of paint and out of them." },
    BananaVEffectDef { name: "Kaleidoscope Dissolve", category: "Transitions (GLSL)", description: "The pictures turn in a kaleidoscope as they change." },
    BananaVEffectDef { name: "Aberration Dissolve", category: "Transitions (GLSL)", description: "The colors pull apart and come together on the other picture." },
    BananaVEffectDef { name: "Tape Dissolve", category: "Transitions (GLSL)", description: "The tape loses its tracking and finds another picture." },
    BananaVEffectDef { name: "Smoke Dissolve", category: "Transitions (GLSL)", description: "Smoke rolls over one picture and clears on the other." },
    BananaVEffectDef { name: "Displace", category: "Warp & 3D", description: "Pushes the picture by its own light, as if seen through wavy glass." },
    BananaVEffectDef { name: "3D Plane", category: "Warp & 3D", description: "The picture on a plane you turn, move and scale in space." },
    BananaVEffectDef { name: "Tile Scramble", category: "Warp & 3D", description: "The picture in tiles thrown about." },
    BananaVEffectDef { name: "Strips", category: "Warp & 3D", description: "The picture cut into strips that slide." },
    BananaVEffectDef { name: "Endless Zoom", category: "Warp & 3D", description: "The picture inside itself, again and again, without end." },
    BananaVEffectDef { name: "Echoes", category: "Warp & 3D", description: "The picture repeated, each time smaller, turned, moved or fainter." },
    BananaVEffectDef { name: "Raindrops", category: "Warp & 3D", description: "Drops on the glass, with a misted window behind them." },
    BananaVEffectDef { name: "Glass Blocks", category: "Warp & 3D", description: "The picture through glass blocks, reeds or hammered glass." },
    BananaVEffectDef { name: "Edge Stretch", category: "Warp & 3D", description: "Draws the picture's edges out over black bars or an uneven frame." },
    BananaVEffectDef { name: "Crystal Prism", category: "Warp & 3D", description: "The picture through a crystal's faces." },
    BananaVEffectDef { name: "Nebula", category: "Generators", description: "Gas lit from inside, with stars through it." },
    BananaVEffectDef { name: "Cloud Ceiling", category: "Generators", description: "A sky of clouds going away to the horizon." },
    BananaVEffectDef { name: "Color Trip", category: "Generators", description: "Clouds whose colors turn round the rainbow." },
    BananaVEffectDef { name: "Hurricane", category: "Generators", description: "A storm's clouds winding round its eye." },
    BananaVEffectDef { name: "Caustics", category: "Generators", description: "The dancing light on a pool's floor." },
    BananaVEffectDef { name: "Night Sky", category: "Generators", description: "Stars that twinkle, and the milky way." },
    BananaVEffectDef { name: "Moon", category: "Generators", description: "A moon with its seas and craters, at any phase." },
    BananaVEffectDef { name: "Grunge", category: "Generators", description: "Stains, scratches and specks of something worn." },
    BananaVEffectDef { name: "Shape", category: "Generators", description: "A shape: ellipse, rectangle, polygon, star, heart, cross or ring." },
    BananaVEffectDef { name: "Dust Motes", category: "Generators", description: "Motes of dust floating in the light." },
    BananaVEffectDef { name: "Lightning Storm", category: "Generators", description: "Many bolts falling from the sky, lighting the picture as they strike." },
    BananaVEffectDef { name: "Muzzle Flash", category: "Generators", description: "The flash of a gun: its core, flame, jets and smoke." },
    BananaVEffectDef { name: "Aura Glow", category: "Light & Glow", description: "A glow of one color near the light and another far from it." },
    BananaVEffectDef { name: "Dark Glow", category: "Light & Glow", description: "Darkness that spreads from the dark parts, deepening silhouettes." },
    BananaVEffectDef { name: "Distant Glow", category: "Light & Glow", description: "Light scattered wide by the air, over the whole picture." },
    BananaVEffectDef { name: "Tube Glow", category: "Light & Glow", description: "An old tube camera's: light that blooms with a dark rim round it." },
    BananaVEffectDef { name: "Rainbow Glow", category: "Light & Glow", description: "A glow whose colors go round the rainbow." },
    BananaVEffectDef { name: "Ring Glow", category: "Light & Glow", description: "Rings of light round the bright parts." },
    BananaVEffectDef { name: "Gradual Glow", category: "Light & Glow", description: "A glow that is strong at one place and fades toward another." },
    BananaVEffectDef { name: "Rainbow Glint", category: "Light & Glow", description: "Stars whose points run through the rainbow." },
    BananaVEffectDef { name: "Edge Rays", category: "Light & Glow", description: "Shafts of light from the outlines." },
    BananaVEffectDef { name: "Auto Flare", category: "Light & Glow", description: "A lens flare that finds the picture's brightest light and follows it." },
    BananaVEffectDef { name: "Light Leak", category: "Light & Glow", description: "Light leaking into the camera and over the picture." },
    BananaVEffectDef { name: "Bokeh Lights", category: "Light & Glow", description: "Discs of light out of focus drifting over the picture." },
    BananaVEffectDef { name: "Flashbulbs", category: "Light & Glow", description: "A crowd's camera flashes over the picture." },
    BananaVEffectDef { name: "Electric Edges", category: "Light & Glow", description: "Discharges crawling along the picture's outlines." },
    BananaVEffectDef { name: "Zoom Punch", category: "Transitions (GLSL)", description: "Rushes into one picture and out of the other." },
    BananaVEffectDef { name: "Elastic Whip", category: "Transitions (GLSL)", description: "The picture stretches, snaps and settles as the other." },
    BananaVEffectDef { name: "Card Flip", category: "Transitions (GLSL)", description: "The picture turns over in space; the other is on its back." },
    BananaVEffectDef { name: "Swing", category: "Transitions (GLSL)", description: "The camera swings past one picture onto the other, with blur." },
    BananaVEffectDef { name: "Doors", category: "Transitions (GLSL)", description: "The picture splits like doors, sliding, swinging or squeezed." },
    BananaVEffectDef { name: "Strip Slide", category: "Transitions (GLSL)", description: "Strips of the picture slide away (or turn over) one by one." },
    BananaVEffectDef { name: "Tile Flip", category: "Transitions (GLSL)", description: "Tiles turn over in a wave; the other picture is on their backs." },
    BananaVEffectDef { name: "Parallax Strips", category: "Transitions (GLSL)", description: "Strips at different depths slide past as the picture changes." },
    BananaVEffectDef { name: "Flutter Cut", category: "Transitions (GLSL)", description: "Cuts back and forth, faster or slower, before it stays." },
    BananaVEffectDef { name: "Channel Change", category: "Transitions (GLSL)", description: "A television changes channel: snow, a jump, the other picture." },
    BananaVEffectDef { name: "Squash", category: "Transitions (GLSL)", description: "One picture is squeezed away by the other." },
    BananaVEffectDef { name: "Turn in Space", category: "Transitions (GLSL)", description: "One picture turns away in space while the other turns in." },
    BananaVEffectDef { name: "Watercolor", category: "Stylize & Retro", description: "Pools of thin paint on rough paper." },
    BananaVEffectDef { name: "Ink Drawing", category: "Stylize & Retro", description: "Clean lines of ink, from the difference of two blurs." },
    BananaVEffectDef { name: "Hatching", category: "Stylize & Retro", description: "Shading made of crossing pen strokes." },
    BananaVEffectDef { name: "Engraving", category: "Stylize & Retro", description: "Lines that swell with the dark, as on a banknote." },
    BananaVEffectDef { name: "Outlines", category: "Stylize & Retro", description: "The picture's outlines alone, in one color or their own." },
    BananaVEffectDef { name: "Double Outlines", category: "Stylize & Retro", description: "The outlines of the outlines: thin twin lines." },
    BananaVEffectDef { name: "Metal", category: "Stylize & Retro", description: "Relief in polished metal, with a room reflected in it." },
    BananaVEffectDef { name: "Ring Halftone", category: "Stylize & Retro", description: "One ink in rings round a place, thick and thin by the light." },
    BananaVEffectDef { name: "Misprint", category: "Stylize & Retro", description: "Cheap printing: the inks out of place on rough paper." },
    BananaVEffectDef { name: "Detail Band", category: "Stylize & Retro", description: "Only the detail between two sizes, on gray or on the picture." },
    BananaVEffectDef { name: "Frosted Glass", category: "Stylize & Retro", description: "Pixels scattered at random, as by rough glass." },
    BananaVEffectDef { name: "Compression", category: "Stylize & Retro", description: "A picture compressed too much: its 8 × 8 blocks show." },
    BananaVEffectDef { name: "Data Mosh", category: "Stylize & Retro", description: "Blocks that go on moving as they should not." },
    BananaVEffectDef { name: "Sensor Noise", category: "Stylize & Retro", description: "A camera's noise in the dark: colored specks and blotches." },
    BananaVEffectDef { name: "Soft Trails", category: "Stylize & Retro", description: "Echoes that blur as they fade." },
    BananaVEffectDef { name: "Feedback", category: "Stylize & Retro", description: "Echoes that zoom, turn and move as a camera's that films its own screen." },
    BananaVEffectDef { name: "Liquid Feedback", category: "Stylize & Retro", description: "Echoes that flow: swirled by noise, pulled by the picture's own light." },
    BananaVEffectDef { name: "RGB Time", category: "Stylize & Retro", description: "Red, green and blue each from its own moment." },
    BananaVEffectDef { name: "Slit Scan", category: "Stylize & Retro", description: "Each part of the picture from another moment." },
    BananaVEffectDef { name: "Frame Blend", category: "Stylize & Retro", description: "Frames before and after averaged, as a slow shutter's." },
    BananaVEffectDef { name: "Time Offset", category: "Stylize & Retro", description: "Shows another moment: so many frames before or after." },
    BananaVEffectDef { name: "Freeze Frame", category: "Stylize & Retro", description: "Holds one frame, always or every so often." },
    BananaVEffectDef { name: "Frame Jitter", category: "Stylize & Retro", description: "Frames out of order, at random, around their own." },
    BananaVEffectDef { name: "Random Cuts", category: "Stylize & Retro", description: "Jumps about the event, staying so long at each place." },
    BananaVEffectDef { name: "Reverse Parts", category: "Stylize & Retro", description: "Plays each stretch of frames backward (or to and fro)." },
    BananaVEffectDef { name: "Motion Detect", category: "Stylize & Retro", description: "Shows what moves from frame to frame." },
    BananaVEffectDef { name: "Steady Light", category: "Stylize & Retro", description: "Takes the flicker out of light that changes from frame to frame." },
    BananaVEffectDef { name: "Temporal Denoise", category: "Stylize & Retro", description: "Takes noise away by comparing each frame with those around it." },
    BananaVEffectDef { name: "Frame Repair", category: "Stylize & Retro", description: "Mends a damaged frame (a flash, a drop-out) from those around it." },
    BananaVEffectDef { name: "Deinterlace", category: "Stylize & Retro", description: "Takes the combing out of interlaced video, only where it moves." },
    BananaVEffectDef { name: "Clock Hands Wipe", category: "Transitions (GLSL)", description: "Hands sweep round a place." },
    BananaVEffectDef { name: "Tile Wipe", category: "Transitions (GLSL)", description: "Tiles change, at random or in order." },
    BananaVEffectDef { name: "Cloud Wipe", category: "Transitions (GLSL)", description: "Clouds part and the other picture is behind." },
    BananaVEffectDef { name: "Sand Wipe", category: "Transitions (GLSL)", description: "Grain by grain, as sand blown across." },
    BananaVEffectDef { name: "Liquid Wipe", category: "Transitions (GLSL)", description: "A liquid folds the other picture in." },
    BananaVEffectDef { name: "Ridge Wipe", category: "Transitions (GLSL)", description: "Along ridges and veins, as ice cracking." },
    BananaVEffectDef { name: "Flame Wipe", category: "Transitions (GLSL)", description: "Tongues of flame rise through the picture." },
    BananaVEffectDef { name: "Plasma Wipe", category: "Transitions (GLSL)", description: "Waves meeting decide where the other picture comes." },
    BananaVEffectDef { name: "Moiré Wipe", category: "Transitions (GLSL)", description: "Two sets of rings crossing decide where the other picture comes." },
    BananaVEffectDef { name: "Light Wipe", category: "Transitions (GLSL)", description: "By the pictures' own light: bright parts first, or dark." },

    // --- Light, Glow & Optical Flares (new rows) ---
    BananaVEffectDef { name: "Film Burn", category: "Light & Glow", description: "Embers crawl out of the highlights and burn through the frame." },
    BananaVEffectDef { name: "Rim Light", category: "Light & Glow", description: "Edge-light rim glow around the subject silhouette." },
    BananaVEffectDef { name: "Glare", category: "Light & Glow", description: "Anamorphic sparkle glare streak on specular highlights." },

    // --- Warp & 3D (new rows) ---
    BananaVEffectDef { name: "Fisheye", category: "Warp & 3D", description: "Wide-angle cylindrical barrel distortion." },
    BananaVEffectDef { name: "Magnifier", category: "Warp & 3D", description: "Telephoto long-lens perspective flattening." },
    BananaVEffectDef { name: "Polar", category: "Warp & 3D", description: "Polar radius distortion over the picture plane." },

    // --- Stylize & Retro (new rows) ---
    BananaVEffectDef { name: "Film Grain", category: "Stylize & Retro", description: "Organic 35mm emulsion grain." },
    BananaVEffectDef { name: "Old Film", category: "Stylize & Retro", description: "Scratches, dust and jittered-35mm decay look." },
    BananaVEffectDef { name: "Video Tape", category: "Stylize & Retro", description: "CRT tracking warble and magnetic-tape decay." },
    BananaVEffectDef { name: "Bad Reception", category: "Stylize & Retro", description: "Signal loss dropout and ghosting." },
];

/// Exports the active sequence & tracks to VEGAS Pro `.veg` XML, OpenTimelineIO `.otio` JSON,
/// CMX 3600 `.edl`, or Final Cut Pro `.fcpxml`.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn export_project_interchange(
    path: &std::path::Path,
    project_name: &str,
    fps: f32,
    clips: &[(String, f32, f32, f32)], // (name, start_sec, dur_sec, speed)
) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("veg")
        .to_lowercase();

    let content = match ext.as_str() {
        "otio" => {
            let mut items = Vec::new();
            for (name, _start, dur, speed) in clips {
                items.push(format!(
                    r#"            {{
              "OTIO_SCHEMA": "Clip.2",
              "name": "{}",
              "source_range": {{
                "OTIO_SCHEMA": "TimeRange.1",
                "start_time": {{ "OTIO_SCHEMA": "RationalTime.1", "rate": {:.2}, "value": 0.0 }},
                "duration": {{ "OTIO_SCHEMA": "RationalTime.1", "rate": {:.2}, "value": {:.2} }}
              }},
              "effects": [{{ "OTIO_SCHEMA": "LinearTimeWarp.1", "time_scalar": {:.3} }}]
            }}"#,
                    json_escape(name),
                    fps,
                    fps,
                    dur * fps,
                    speed
                ));
            }
            format!(
                r#"{{
  "OTIO_SCHEMA": "Timeline.1",
  "name": "{}",
  "tracks": {{
    "OTIO_SCHEMA": "Stack.1",
    "children": [
      {{
        "OTIO_SCHEMA": "Track.1",
        "name": "V1",
        "kind": "Video",
        "children": [
{}
        ]
      }}
    ]
  }}
}}"#,
                json_escape(project_name),
                items.join(",\n")
            )
        }
        "edl" => {
            let mut lines = vec![
                format!("TITLE: {}", project_name),
                "FCM: NON-DROP FRAME".to_string(),
                String::new(),
            ];
            let mut rec_in = 0.0_f32;
            for (idx, (name, _start, dur, _speed)) in clips.iter().enumerate() {
                let rec_out = rec_in + *dur;
                lines.push(format!(
                    "{:03}  AX       V     C        00:00:00:00 {:02}:{:02}:{:02}:00 {:02}:{:02}:{:02}:00 {:02}:{:02}:{:02}:00",
                    idx + 1,
                    (*dur as u32) / 3600,
                    ((*dur as u32) % 3600) / 60,
                    (*dur as u32) % 60,
                    (rec_in as u32) / 3600,
                    ((rec_in as u32) % 3600) / 60,
                    (rec_in as u32) % 60,
                    (rec_out as u32) / 3600,
                    ((rec_out as u32) % 3600) / 60,
                    (rec_out as u32) % 60,
                ));
                lines.push(format!("* FROM CLIP NAME: {}", name));
                rec_in = rec_out;
            }
            lines.join("\n")
        }
        "xml" | "fcpxml" => {
            let mut spine = Vec::new();
            let mut offset = 0.0_f32;
            for (name, _start, dur, _speed) in clips {
                spine.push(format!(
                    r#"            <asset-clip name="{}" offset="{:.2}s" duration="{:.2}s" format="r1"/>"#,
                    name, offset, dur
                ));
                offset += *dur;
            }
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE fcpxml>
<fcpxml version="1.10">
  <resources>
    <format id="r1" name="FFVideoFormat1080p30" frameDuration="100/{:.0}s" width="1920" height="1080"/>
  </resources>
  <library>
    <event name="{}">
      <project name="{}">
        <sequence format="r1">
          <spine>
{}
          </spine>
        </sequence>
      </project>
    </event>
  </library>
</fcpxml>"#,
                fps * 100.0,
                project_name,
                project_name,
                spine.join("\n")
            )
        }
        _ => {
            // VEGAS Pro / BananaV .veg XML project format
            let mut events = Vec::new();
            let mut offset = 0.0_f32;
            for (idx, (name, _start, dur, speed)) in clips.iter().enumerate() {
                events.push(format!(
                    r#"      <VideoEvent id="{}" name="{}" start="{:.3}s" length="{:.3}s" playbackRate="{:.3}" underfill="0.0"/>"#,
                    idx + 1,
                    name,
                    offset,
                    dur,
                    speed
                ));
                offset += *dur;
            }
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<VegasProject version="21.0" generator="Grain + BananaV 0.3.0" name="{}" colorSpace="ACES_1.3_32f" frameRate="{:.2}">
  <Tracks>
    <VideoTrack index="1" name="Video 1" compositeMode="SourceAlpha">
{}
    </VideoTrack>
  </Tracks>
</VegasProject>"#,
                project_name,
                fps,
                events.join("\n")
            )
        }
    };

    std::fs::write(path, content).map_err(|e| format!("write {}: {}", path.display(), e))?;
    Ok(format!("Saved BananaV / VEGAS interchange file → {}", path.display()))
}

/// Applies ACES 1.3 RRT + ODT tone-mapping and Lift/Gamma/Gain/Offset in 32-bit float space.
pub fn apply_aces_and_lgg(
    px: &mut [[f32; 3]],
    aces_enabled: bool,
    view: AcesViewTransform,
    lift: [f32; 3],
    gamma: [f32; 3],
    gain: [f32; 3],
    offset: [f32; 3],
) {
    let lgg_active = lift.iter().any(|v| v.abs() > 0.001)
        || gamma.iter().any(|v| (*v - 1.0).abs() > 0.001)
        || gain.iter().any(|v| (*v - 1.0).abs() > 0.001)
        || offset.iter().any(|v| v.abs() > 0.001);

    if !aces_enabled && !lgg_active {
        return;
    }

    for p in px.iter_mut() {
        for c in 0..3 {
            let mut x = p[c];
            if lgg_active {
                // ASC-CDL / Lift-Gamma-Gain-Offset formula
                x = (x * (gain[c] - lift[c]) + lift[c] + offset[c]).max(0.0);
                let g_inv = 1.0 / gamma[c].max(0.1);
                x = x.powf(g_inv);
            }
            if aces_enabled {
                // Stephen Hill / Narkowicz ACES 1.3 RRT+ODT rational polynomial fit
                match view {
                    AcesViewTransform::SrgbRec709 | AcesViewTransform::DciP3 => {
                        let a = 2.51_f32;
                        let b = 0.03_f32;
                        let c_k = 2.43_f32;
                        let d = 0.59_f32;
                        let e = 0.14_f32;
                        let v = x.max(0.0);
                        x = ((v * (a * v + b)) / (v * (c_k * v + d) + e)).clamp(0.0, 1.0);
                    }
                    AcesViewTransform::Rec2020Pq => {
                        let v = (x.max(0.0) * 1.18).powf(0.85);
                        x = v.clamp(0.0, 1.0);
                    }
                    AcesViewTransform::AcesCctLog => {
                        let v = x.max(0.0001);
                        x = ((v.log2() + 9.72) / 17.52).clamp(0.0, 1.0);
                    }
                    AcesViewTransform::LinearAces2065 => {
                        x = x.clamp(0.0, 1.0);
                    }
                }
            }
            p[c] = x.clamp(0.0, 1.0);
        }
    }
}

/// Generates a procedural frame with default generator parameters.
pub fn generate_procedural_frame(kind: GeneratorKind, w: usize, h: usize, time_sec: f32) -> Vec<u8> {
    generate_procedural_frame_with(kind, w, h, time_sec, &GeneratorParams::default())
}

/// Generates a procedural frame using per-clip generator parameters.
pub fn generate_procedural_frame_with(
    kind: GeneratorKind,
    w: usize,
    h: usize,
    time_sec: f32,
    params: &GeneratorParams,
) -> Vec<u8> {
    let mut out = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    if w == 0 || h == 0 { return out; }
    let time_sec = if time_sec.is_finite() { time_sec.max(0.0) } else { 0.0 };
    let put = |out: &mut [u8], x: usize, y: usize, c: [u8; 3]| {
        if x < w && y < h {
            let i = (y * w + x) * 4;
            out[i] = c[0]; out[i + 1] = c[1]; out[i + 2] = c[2]; out[i + 3] = 255;
        }
    };

    match kind {
        GeneratorKind::SmpteBars => {
            // SMPTE-style color bars + castellation + PLUGE-ish footer.
            let bars: [[u8; 3]; 7] = [[192,192,192],[192,192,0],[0,192,192],[0,192,0],[192,0,192],[192,0,0],[0,0,192]];
            for y in 0..h {
                for x in 0..w {
                    let bi = (x * 7 / w.max(1)).min(6);
                    let c = if y < h * 3 / 4 {
                        bars[bi]
                    } else if y < h * 7 / 8 {
                        match bi { 0 => [255,255,255], 1 => [0,0,255], 2 => [192,192,192], 3 => [0,0,0], 4 => [16,16,16], 5 => [0,0,0], _ => [255,255,255] }
                    } else {
                        let v = ((x as f32 / w.max(1) as f32) * 255.0) as u8;
                        [v, v, v]
                    };
                    put(&mut out, x, y, c);
                }
            }
        }
        GeneratorKind::None => { for px in out.chunks_exact_mut(4) { px[0]=0; px[1]=0; px[2]=0; px[3]=255; } }
        GeneratorKind::Checkerboard => {
            let cell = (w.min(h) / 16).max(8);
            let drift = ((time_sec * 12.0) as usize) % cell.max(1);
            for y in 0..h { for x in 0..w {
                let on = (((x + drift) / cell) + ((y + drift) / cell)) % 2 == 0;
                put(&mut out, x, y, params.colors[if on { 1 } else { 0 }]);
            }}
        }
        GeneratorKind::ColorGradient => {
            // Four editable stops, blended with a subtle radial bias.
            for y in 0..h { let fy = y as f32 / h.max(1) as f32; for x in 0..w {
                let fx = x as f32 / w.max(1) as f32;
                let dx = fx - 0.5; let dy = fy - 0.5;
                let radial = (1.0 - (dx*dx + dy*dy).sqrt() * 2.0).clamp(0.0,1.0);
                let t = (fx * 0.55 + fy * 0.35 + radial * 0.10).clamp(0.0,1.0);
                let c = if t < 1.0 / 3.0 { lerp_rgb(params.colors[0], params.colors[1], t * 3.0) }
                    else if t < 2.0 / 3.0 { lerp_rgb(params.colors[1], params.colors[2], t * 3.0 - 1.0) }
                    else { lerp_rgb(params.colors[2], params.colors[3], t * 3.0 - 2.0) };
                put(&mut out, x, y, c);
            }}
        }
        GeneratorKind::TextTitle => {
            // Static title generator. Type size is derived from source height,
            // so a title occupies the same fraction at 720p, 1080p or 4K.
            for y in 0..h { for x in 0..w {
                let t = x as f32 / w.saturating_sub(1).max(1) as f32;
                let c = lerp_rgb(params.colors[0], params.colors[1], t);
                put(&mut out, x, y, c);
            }}
            let chars = params.title.chars().count().max(1);
            let scale = ((h as f32 * params.title_size / 100.0 / 7.0).round() as usize)
                .min(w / (chars * 6).max(1))
                .max(1);
            draw_text_centered(&mut out, w, h, &params.title, w / 2, h / 2, scale, params.colors[3]);
        }
        GeneratorKind::FourColorGradient => {
            // Bilinear corner blend around an adjustable pivot. Center X/Y are
            // normalised -1..1 so 0.000 (screenshot default) is dead center.
            let cx = (0.5 + params.center_x.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999);
            let cy = (0.5 + params.center_y.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999);
            for y in 0..h {
                let fy = y as f32 / h.saturating_sub(1).max(1) as f32;
                let ty = if fy < cy { (fy / cy) * 0.5 } else { 0.5 + ((fy - cy) / (1.0 - cy)) * 0.5 };
                for x in 0..w {
                    let fx = x as f32 / w.saturating_sub(1).max(1) as f32;
                    let tx = if fx < cx { (fx / cx) * 0.5 } else { 0.5 + ((fx - cx) / (1.0 - cx)) * 0.5 };
                    let top = lerp_rgb(params.colors[0], params.colors[1], tx);
                    let bottom = lerp_rgb(params.colors[2], params.colors[3], tx);
                    put(&mut out, x, y, lerp_rgb(top, bottom, ty));
                }
            }
        }
        GeneratorKind::SolidColor => {
            let c = params.colors[0];
            for px in out.chunks_exact_mut(4) { px[0]=c[0]; px[1]=c[1]; px[2]=c[2]; px[3]=255; }
        }
        GeneratorKind::PerlinNoiseTexture => {
            for y in 0..h { for x in 0..w {
                let nx = x as f32 * 0.035; let ny = y as f32 * 0.035;
                let t = time_sec;
                let n = fbm(nx + t * 0.08, ny + t * 0.05) * 0.5 + 0.5;
                let n2 = fbm(nx * 2.1 + 7.0 - t * 0.03, ny * 2.1 + 3.0 + t * 0.04) * 0.5 + 0.5;
                let v = (n * 0.78 + n2 * 0.22).clamp(0.0,1.0);
                let c = lerp_rgb(params.colors[0], params.colors[1], v);
                put(&mut out, x, y, c);
            }}
        }
        GeneratorKind::CreditRoll => {
            // Scrolling credit roll. Every glyph is scaled from source height.
            for y in 0..h { for x in 0..w { put(&mut out, x, y, params.colors[0]); }}
            let lines = ["GRAIN", "NON-DESTRUCTIVE NLE", "GENERATED MEDIA", "KEVIN MACLEOD - OVERCAST", "THE END"];
            let scroll = (time_sec * (h as f32 * 0.06)) as i32;
            let line_h = (h / 11).max(12);
            let span = (h as i32 + line_h as i32 * lines.len() as i32).max(1);
            let top = h as i32 + line_h as i32 - scroll.rem_euclid(span);
            let scale = ((line_h as f32 * 0.62 / 7.0).round() as usize).max(1);
            for k in 0..lines.len() {
                let y = top + k as i32 * line_h as i32;
                if y < -(line_h as i32) || y > h as i32 { continue; }
                draw_text_centered(
                    &mut out, w, h, lines[k], w / 2,
                    (y + line_h as i32 / 2).clamp(0, h as i32) as usize,
                    scale, params.colors[3],
                );
            }
        }
        GeneratorKind::TimecodeBurnIn => {
            // Frame-accurate HH:MM:SS:FF burn-in on a solid editable backdrop.
            let bg = params.colors[0];
            for px in out.chunks_exact_mut(4) { px[0]=bg[0]; px[1]=bg[1]; px[2]=bg[2]; px[3]=255; }
            let fps = 30u32;
            let total_frames = (time_sec * fps as f32).round() as u64;
            let fr = (total_frames % fps as u64) as u32;
            let total_sec = total_frames / fps as u64;
            let s = (total_sec % 60) as u32; let m = ((total_sec / 60) % 60) as u32; let hh = (total_sec / 3600) as u32;
            let text = format!("{hh:02}:{m:02}:{s:02}:{fr:02}");
            draw_timecode(&mut out, w, h, &text, params.colors[3]);
        }
        GeneratorKind::TestGrid => {
            // Crosshair, safe-action/safe-title cages, aspect grid, corner labels as digits.
            let bg = params.colors[0];
            let accent = params.colors[3];
            for px in out.chunks_exact_mut(4) { px[0]=bg[0]; px[1]=bg[1]; px[2]=bg[2]; px[3]=255; }
            let major_step = ((w.min(h) as f32 / 24.0).round() as usize).max(8);
            let minor_step = (major_step / 4).max(2);
            for y in 0..h { for x in 0..w {
                let major = x % major_step == 0 || y % major_step == 0;
                let minor = x % minor_step == 0 || y % minor_step == 0;
                let cx = (w / 2).abs_diff(x); let cy = (h / 2).abs_diff(y);
                let c = if cx == 0 || cy == 0 { [235,235,235] }
                    else if major { [90,96,110] } else if minor { [42,46,56] } else { [18,20,26] };
                put(&mut out, x, y, c);
            }}
            // Safe action (90%) and safe title (80%).
            draw_rect(&mut out, w, h, w*5/100, h*5/100, w*9/10, h*9/10, params.colors[1]);
            draw_rect(&mut out, w, h, w/10, h/10, w*4/5, h*4/5, accent);
            draw_digit_centered(&mut out, w, h, (time_sec * 30.0) as u32 % 10, w/2, h/2, (h / 180).max(2), accent);
            let scale = (h / 120).max(2);
            draw_text_centered(&mut out, w, h, "TEST PATTERN", w / 2, h * 7 / 8, scale, accent);
        }
        GeneratorKind::Black => {
            for px in out.chunks_exact_mut(4) { px[0]=0; px[1]=0; px[2]=0; px[3]=255; }
        }
        GeneratorKind::White => {
            for px in out.chunks_exact_mut(4) { px[0]=255; px[1]=255; px[2]=255; px[3]=255; }
        }
        GeneratorKind::RadialGradient => {
            let cx = (0.5 + params.center_x.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999);
            let cy = (0.5 + params.center_y.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999);
            let cxi = cx * w as f32; let cyi = cy * h as f32;
            let maxr = (cxi.min(w as f32 - cxi).max(1.0)).hypot(cyi.min(h as f32 - cyi).max(1.0));
            for y in 0..h { for x in 0..w {
                let dx = x as f32 - cxi; let dy = y as f32 - cyi;
                let t = ((dx*dx + dy*dy).sqrt() / maxr).clamp(0.0, 1.0);
                let ring = (t * 3.0).clamp(0.0, 3.0);
                let c = if ring < 1.0 { lerp_rgb(params.colors[0], params.colors[1], ring) }
                    else if ring < 2.0 { lerp_rgb(params.colors[1], params.colors[2], ring - 1.0) }
                    else { lerp_rgb(params.colors[2], params.colors[3], ring - 2.0) };
                put(&mut out, x, y, c);
            }}
        }
        GeneratorKind::StripePattern => {
            let angle = params.center_x.clamp(-1.0, 1.0) * std::f32::consts::PI;
            let freq = (params.title_size.clamp(2.0, 30.0) * 0.5).max(0.5);
            let (ca, sa) = (angle.cos(), angle.sin());
            for y in 0..h { for x in 0..w {
                let u = (x as f32 * ca + y as f32 * sa) / (w.max(h) as f32) * freq * 20.0;
                let on = u.rem_euclid(2.0) < 1.0;
                put(&mut out, x, y, params.colors[if on { 1 } else { 0 }]);
            }}
        }
        GeneratorKind::ConcentricRings => {
            let cx = (0.5 + params.center_x.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999) * w as f32;
            let cy = (0.5 + params.center_y.clamp(-1.0, 1.0) * 0.5).clamp(0.001, 0.999) * h as f32;
            let rings = params.title_size.clamp(2.0, 30.0).round().max(2.0) as usize;
            let maxr = (cx.min(w as f32 - cx).max(1.0)).hypot(cy.min(h as f32 - cy).max(1.0));
            for y in 0..h { for x in 0..w {
                let dx = x as f32 - cx; let dy = y as f32 - cy;
                let r = (dx*dx + dy*dy).sqrt() / maxr;
                let band = (r * rings as f32 * 2.0).floor() as usize % 2 == 0;
                put(&mut out, x, y, params.colors[if band { 0 } else { 3 }]);
            }}
        }
        GeneratorKind::Plasma => {
            let t = time_sec;
            for y in 0..h { for x in 0..w {
                let fx = x as f32 / w.max(1) as f32; let fy = y as f32 / h.max(1) as f32;
                let v = ( (fx*10.0 + t).sin() + (fy*8.0 - t*0.7).sin()
                    + ((fx+fy)*6.0 + t*1.3).sin() ) / 3.0 * 0.5 + 0.5;
                let v = v.clamp(0.0, 1.0);
                put(&mut out, x, y, lerp_rgb(params.colors[0], params.colors[3], v));
            }}
        }
        GeneratorKind::Scanlines => {
            let bg = params.colors[0];
            for px in out.chunks_exact_mut(4) { px[0]=bg[0]; px[1]=bg[1]; px[2]=bg[2]; px[3]=255; }
            let spacing = ((h as f32 / 90.0).round() as usize).max(2);
            for y in (0..h).step_by(spacing) {
                for x in 0..w {
                    let i = (y*w+x)*4;
                    out[i] = out[i].saturating_sub(40); out[i+1] = out[i+1].saturating_sub(40); out[i+2] = out[i+2].saturating_sub(40);
                }
            }
            // Vignette depends on resolution.
            let cx = w as f32 * 0.5; let cy = h as f32 * 0.5;
            let maxr = cx.hypot(cy);
            for y in 0..h { for x in 0..w {
                let r = ((x as f32 - cx).hypot(y as f32 - cy)) / maxr;
                let darken = (1.0 - r*r*0.55).clamp(0.6, 1.0);
                let i = (y*w+x)*4;
                out[i] = (out[i] as f32 * darken) as u8;
                out[i+1] = (out[i+1] as f32 * darken) as u8;
                out[i+2] = (out[i+2] as f32 * darken) as u8;
            }}
        }
        GeneratorKind::LensFlare => {
            let bg = params.colors[0];
            for px in out.chunks_exact_mut(4) { px[0]=bg[0]; px[1]=bg[1]; px[2]=bg[2]; px[3]=255; }
            let cx = (0.5 + params.center_x.clamp(-1.0, 1.0) * 0.4) * w as f32;
            let cy = (0.5 + params.center_y.clamp(-1.0, 1.0) * 0.4) * h as f32;
            let maxr = w.min(h) as f32 * 0.45;
            for y in 0..h { for x in 0..w {
                let dx = x as f32 - cx; let dy = y as f32 - cy;
                let r = (dx*dx + dy*dy).sqrt();
                let glow = (1.0 - (r / maxr).clamp(0.0, 1.0)).powf(2.2);
                let streak = (1.0 - (dy.abs() / (maxr * 0.08)).clamp(0.0, 1.0)).powf(8.0) * (1.0 - (dx.abs() / maxr).clamp(0.0, 1.0));
                let v = (glow * 0.8 + streak * 0.5).clamp(0.0, 1.0);
                let c = lerp_rgb(params.colors[0], params.colors[3], v);
                put(&mut out, x, y, c);
            }}
        }
    }
    out
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t).round() as u8;
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

fn gradient_color(t: f32) -> (u8,u8,u8) {
    let stops = [(0.0,(24,34,96)),(0.25,(59,196,232)),(0.5,(255,184,76)),(0.75,(216,90,156)),(1.0,(238,244,255))];
    let mut a = stops[0]; let mut b = stops[stops.len()-1];
    for w in stops.windows(2) { if t >= w[0].0 && t <= w[1].0 { a=w[0]; b=w[1]; break; } }
    let f = if (b.0-a.0).abs() < f32::EPSILON { 0.0 } else { (t-a.0)/(b.0-a.0) };
    let lerp = |x:u8,y:u8| ((x as f32 + (y as f32-x as f32)*f).clamp(0.0,255.0)) as u8;
    (lerp(a.1.0,b.1.0), lerp(a.1.1,b.1.1), lerp(a.1.2,b.1.2))
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32,f32,f32) {
    let h = h.rem_euclid(360.0) / 60.0; let c = v * s; let x = c * (1.0 - (h % 2.0 - 1.0).abs()); let m = v - c;
    let (r,g,b) = if h < 1.0 {(c,x,0.0)} else if h < 2.0 {(x,c,0.0)} else if h < 3.0 {(0.0,c,x)} else if h < 4.0 {(0.0,x,c)} else if h < 5.0 {(x,0.0,c)} else {(c,0.0,x)};
    (r+m,g+m,b+m)
}

fn hash2(x: i32, y: i32) -> f32 {
    let mut n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32; let yi = y.floor() as i32; let fx = x - x.floor(); let fy = y - y.floor();
    let sx = fx*fx*(3.0-2.0*fx); let sy = fy*fy*(3.0-2.0*fy);
    let a = hash2(xi,yi); let b = hash2(xi+1,yi); let c = hash2(xi,yi+1); let d = hash2(xi+1,yi+1);
    let ab = a + (b-a)*sx; let cd = c + (d-c)*sx; ab + (cd-ab)*sy
}

fn fbm(x: f32, y: f32) -> f32 {
    let mut v = 0.0; let mut amp = 0.5; let mut freq = 1.0; let mut norm = 0.0;
    for _ in 0..4 { v += value_noise(x*freq, y*freq) * amp; norm += amp; amp *= 0.5; freq *= 2.0; }
    (v / norm) * 2.0 - 1.0
}

fn draw_rect(out: &mut [u8], w: usize, h: usize, x0: usize, y0: usize, rw: usize, rh: usize, c: [u8;3]) {
    for y in y0..(y0+rh).min(h) { for x in x0..(x0+rw).min(w) {
        if (x==x0 || x==(x0+rw).min(w)-1 || y==y0 || y==(y0+rh).min(h)-1) && x < w && y < h {
            let i=(y*w+x)*4; out[i]=c[0]; out[i+1]=c[1]; out[i+2]=c[2]; out[i+3]=255;
        }
    }}
}

fn draw_digit_centered(out: &mut [u8], w: usize, h: usize, digit: u32, cx: usize, cy: usize, scale: usize, c: [u8; 3]) {
    let s=scale.max(1); let ox=cx.saturating_sub(3*s); let oy=cy.saturating_sub(4*s);
    draw_digit(out, w, h, (digit%10) as u8, ox, oy, s, c);
}

fn draw_timecode(out: &mut [u8], w: usize, h: usize, text: &str, c: [u8; 3]) {
    // Fit the burn-in to ~72% of frame width without ignoring vertical scale.
    let chars = text.chars().count().max(1);
    let s = ((w as f32 / (chars as f32 * 6.0) * 0.72).round() as usize)
        .min((h as f32 / 14.0).round().max(1.0) as usize)
        .max(1);
    let total_w = chars * 6 * s;
    let mut x = w.saturating_sub(total_w) / 2; let y = h.saturating_sub(7*s) / 2;
    // dark band
    let band_y = y.saturating_sub(s); let band_h = 9*s;
    for yy in band_y..(band_y+band_h).min(h) { for xx in x.saturating_sub(s)..(x+total_w+s).min(w) { let i=(yy*w+xx)*4; out[i]=0; out[i+1]=0; out[i+2]=0; out[i+3]=255; }}
    for ch in text.chars() { if ch == ':' { draw_colon(out,w,h,x,y,s,c); } else if ch.is_ascii_digit() { draw_digit(out,w,h,ch as u8 - b'0',x,y,s,c); } x += 6*s; }
}

/// 5x7 ASCII glyphs shared by generator text and composited title overlays.
fn glyph_rows(ch: char) -> [u8; 7] {
    let c = ch.to_ascii_uppercase();
    match c {
        '0' => [0b01110,0b10001,0b10011,0b10101,0b11001,0b10001,0b01110],
        '1' => [0b00100,0b01100,0b00100,0b00100,0b00100,0b00100,0b01110],
        '2' => [0b01110,0b10001,0b00001,0b00010,0b00100,0b01000,0b11111],
        '3' => [0b11111,0b00010,0b00100,0b00010,0b00001,0b10001,0b01110],
        '4' => [0b00010,0b00110,0b01010,0b10010,0b11111,0b00010,0b00010],
        '5' => [0b11111,0b10000,0b11110,0b00001,0b00001,0b10001,0b01110],
        '6' => [0b00110,0b01000,0b10000,0b11110,0b10001,0b10001,0b01110],
        '7' => [0b11111,0b00001,0b00010,0b00100,0b01000,0b01000,0b01000],
        '8' => [0b01110,0b10001,0b10001,0b01110,0b10001,0b10001,0b01110],
        '9' => [0b01110,0b10001,0b10001,0b01111,0b00001,0b00010,0b01100],
        'A' => [0b01110,0b10001,0b10001,0b11111,0b10001,0b10001,0b10001],
        'B' => [0b11110,0b10001,0b10001,0b11110,0b10001,0b10001,0b11110],
        'C' => [0b01111,0b10000,0b10000,0b10000,0b10000,0b10000,0b01111],
        'D' => [0b11110,0b10001,0b10001,0b10001,0b10001,0b10001,0b11110],
        'E' => [0b11111,0b10000,0b10000,0b11110,0b10000,0b10000,0b11111],
        'F' => [0b11111,0b10000,0b10000,0b11110,0b10000,0b10000,0b10000],
        'G' => [0b01111,0b10000,0b10000,0b10111,0b10001,0b10001,0b01110],
        'H' => [0b10001,0b10001,0b10001,0b11111,0b10001,0b10001,0b10001],
        'I' => [0b01110,0b00100,0b00100,0b00100,0b00100,0b00100,0b01110],
        'J' => [0b00111,0b00010,0b00010,0b00010,0b00010,0b10010,0b01100],
        'K' => [0b10001,0b10010,0b10100,0b11000,0b10100,0b10010,0b10001],
        'L' => [0b10000,0b10000,0b10000,0b10000,0b10000,0b10000,0b11111],
        'M' => [0b10001,0b11011,0b10101,0b10101,0b10001,0b10001,0b10001],
        'N' => [0b10001,0b11001,0b10101,0b10011,0b10001,0b10001,0b10001],
        'O' => [0b01110,0b10001,0b10001,0b10001,0b10001,0b10001,0b01110],
        'P' => [0b11110,0b10001,0b10001,0b11110,0b10000,0b10000,0b10000],
        'Q' => [0b01110,0b10001,0b10001,0b10001,0b10101,0b10010,0b01101],
        'R' => [0b11110,0b10001,0b10001,0b11110,0b10100,0b10010,0b10001],
        'S' => [0b01111,0b10000,0b10000,0b01110,0b00001,0b00001,0b11110],
        'T' => [0b11111,0b00100,0b00100,0b00100,0b00100,0b00100,0b00100],
        'U' => [0b10001,0b10001,0b10001,0b10001,0b10001,0b10001,0b01110],
        'V' => [0b10001,0b10001,0b10001,0b10001,0b10001,0b01010,0b00100],
        'W' => [0b10001,0b10001,0b10001,0b10101,0b10101,0b11011,0b10001],
        'X' => [0b10001,0b10001,0b01010,0b00100,0b01010,0b10001,0b10001],
        'Y' => [0b10001,0b10001,0b01010,0b00100,0b00100,0b00100,0b00100],
        'Z' => [0b11111,0b00001,0b00010,0b00100,0b01000,0b10000,0b11111],
        ':' => [0b00000,0b00100,0b00100,0b00000,0b00100,0b00100,0b00000],
        '.' => [0b00000,0b00000,0b00000,0b00000,0b00000,0b01100,0b01100],
        '-' => [0b00000,0b00000,0b00000,0b11111,0b00000,0b00000,0b00000],
        '/' => [0b00001,0b00010,0b00010,0b00100,0b01000,0b01000,0b10000],
        '?' => [0b01110,0b10001,0b00001,0b00010,0b00100,0b00000,0b00100],
        _ => [0; 7],
    }
}

fn draw_text_scaled(out: &mut [u8], w: usize, h: usize, text: &str, ox: usize, oy: usize, s: usize, c: [u8; 3]) {
    for (i, ch) in text.chars().enumerate() {
        let g = glyph_rows(ch);
        let gx = ox + i * 6 * s;
        for row in 0..7 {
            for col in 0..5 {
                if g[row] & (1 << (4 - col)) == 0 { continue; }
                for dy in 0..s {
                    for dx in 0..s {
                        let x = gx + col * s + dx;
                        let y = oy + row * s + dy;
                        if x < w && y < h {
                            let idx = (y * w + x) * 4;
                            out[idx] = c[0]; out[idx + 1] = c[1]; out[idx + 2] = c[2]; out[idx + 3] = 255;
                        }
                    }
                }
            }
        }
    }
}

fn draw_text_centered(out: &mut [u8], w: usize, h: usize, text: &str, cx: usize, cy: usize, s: usize, c: [u8; 3]) {
    let width = text.chars().count() * 6 * s;
    let height = 7 * s;
    let ox = w.saturating_sub(width) / 2 + cx.saturating_sub(w / 2);
    let oy = h.saturating_sub(height) / 2 + cy.saturating_sub(h / 2);
    draw_text_scaled(out, w, h, text, ox, oy, s, c);
}

/// One active title overlay for pixel-space compositing. Geometry is in
/// percentages so the same title is identical in preview and full-res export.
pub struct TextOverlaySpec<'a> {
    pub text: &'a str,
    pub size_pct: f32,
    pub x_pct: f32,
    pub y_pct: f32,
    pub color: [u8; 3],
}

/// Draw active text overlays into a full-resolution RGBA frame. Type scale is
/// derived from source height, with a width guard for long titles.
pub fn draw_text_overlays(out: &mut [u8], w: usize, h: usize, items: &[TextOverlaySpec<'_>]) {
    for item in items {
        if item.text.is_empty() || w == 0 || h == 0 { continue; }
        let chars = item.text.chars().count().max(1);
        let wanted = (h as f32 * item.size_pct.max(0.1) / 100.0 / 7.0).round().max(1.0) as usize;
        let s = wanted.min(w / (chars * 6).max(1)).max(1);
        let cx = (w as f32 * item.x_pct / 100.0).round() as usize;
        let cy = (h as f32 * item.y_pct / 100.0).round() as usize;
        draw_text_centered(out, w, h, item.text, cx, cy, s, item.color);
    }
}

fn draw_digit(out: &mut [u8], w: usize, h: usize, d: u8, ox: usize, oy: usize, s: usize, c: [u8;3]) {
    let font: [[u8;7];10] = [
        [0b01110,0b10001,0b10011,0b10101,0b11001,0b10001,0b01110],
        [0b00100,0b01100,0b00100,0b00100,0b00100,0b00100,0b01110],
        [0b01110,0b10001,0b00001,0b00010,0b00100,0b01000,0b11111],
        [0b11111,0b00010,0b00100,0b00010,0b00001,0b10001,0b01110],
        [0b00010,0b00110,0b01010,0b10010,0b11111,0b00010,0b00010],
        [0b11111,0b10000,0b11110,0b00001,0b00001,0b10001,0b01110],
        [0b00110,0b01000,0b10000,0b11110,0b10001,0b10001,0b01110],
        [0b11111,0b00001,0b00010,0b00100,0b01000,0b01000,0b01000],
        [0b01110,0b10001,0b10001,0b01110,0b10001,0b10001,0b01110],
        [0b01110,0b10001,0b10001,0b01111,0b00001,0b00010,0b01100],
    ];
    let d=(d%10) as usize;
    for row in 0..7 { for col in 0..5 { if font[d][row] & (1<<(4-col)) != 0 {
        for dy in 0..s { for dx in 0..s { let x=ox+col*s+dx; let y=oy+row*s+dy; if x<w && y<h { let i=(y*w+x)*4; out[i]=c[0]; out[i+1]=c[1]; out[i+2]=c[2]; out[i+3]=255; }}}
    }}}
}

fn draw_colon(out: &mut [u8], w: usize, h: usize, ox: usize, oy: usize, s: usize, c: [u8;3]) {
    for &y in &[2usize,5usize] { for dy in 0..s { for dx in 0..s { let x=ox+s+dx; let yy=oy+y*s+dy; if x<w && yy<h { let i=(yy*w+x)*4; out[i]=c[0]; out[i+1]=c[1]; out[i+2]=c[2]; out[i+3]=255; }}}}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_every_live_generator() {
        // Every real, selectable generator must be represented in the catalog;
        // the catalog may also list additional BananaV pack generators that are
        // not yet wired into the GeneratorKind enum.
        for kind in GeneratorKind::GENERATORS {
            let def = BANANAV_120_VIDEO_CATALOG
                .iter()
                .find(|d| d.category == "Generators" && GeneratorKind::from_label(d.name) == Some(*kind))
                .unwrap_or_else(|| panic!("live generator missing from catalog: {}", GeneratorKind::label(*kind)));
            let px = generate_procedural_frame_with(*kind, 16, 9, 0.0, &GeneratorParams::default());
            assert_eq!(px.len(), 16 * 9 * 4, "{} produced wrong frame size", def.name);
            assert!(px.chunks_exact(4).any(|p| p[3] == 255), "{} produced no pixels", def.name);
        }
    }

    #[test]
    fn generator_params_roundtrip_with_title() {
        let mut params = GeneratorParams {
            title: "RESOLUTION SCALED".into(),
            title_size: 18.5,
            ..Default::default()
        };
        params.colors[3] = [11, 22, 33];
        let json = serde_json::to_string(&params).expect("serialize params");
        let back: GeneratorParams = serde_json::from_str(&json).expect("deserialize params");
        assert_eq!(back, params);
    }

    #[test]
    fn title_generator_scales_with_source_height() {
        let mut params = GeneratorParams::default();
        params.title = "GRAIN".into();
        params.title_size = 12.0;
        params.colors[3] = [255, 255, 255];
        let bright = |w: usize, h: usize| {
            let px = generate_procedural_frame_with(
                GeneratorKind::TextTitle, w, h, 0.0, &params,
            );
            px.as_chunks::<4>().0.iter()
                .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
                .count()
        };
        let small = bright(640, 360);
        let large = bright(1280, 720);
        assert!(small > 0, "small title produced no pixels");
        assert!(large > small * 3, "title did not scale with source height: {small} -> {large}");
    }
}

