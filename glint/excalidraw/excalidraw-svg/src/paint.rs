//! Paint paths directly from the core. Each point is written once, with
//! two decimal places at most, to keep the component's replies small.

use std::fmt::{self, Write as _};

use excalidraw_core::{
    color::{self, Rgba},
    geom::{PathOp, Pt},
    model::{Element, Scene},
    shape::{self, Paint},
};

pub(super) fn number(n: f64) -> impl fmt::Display {
    struct Number(f64);
    impl fmt::Display for Number {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            // Bound the input to a drawing's coordinate range. Values
            // beyond this would not fit in a view in any case.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = (self.0.abs().min(1e10) * 100.).round() as u64;
            if self.0 < 0. && v > 0 {
                f.write_char('-')?;
            }
            write!(f, "{}", v / 100)?;
            match v % 100 {
                0 => Ok(()),
                p if p % 10 == 0 => write!(f, ".{}", p / 10),
                p => write!(f, ".{p:02}"),
            }
        }
    }
    Number(n)
}

pub(super) fn attr(name: &str, c: Rgba) -> String {
    match c.3 {
        0 => format!(r#"{name}="none""#),
        255 => format!(r#"{name}="{}""#, c.css()),
        a => format!(
            r#"{name}="{}" {name}-opacity="{}""#,
            c.css(),
            number(f64::from(a) / 255.)
        ),
    }
}

pub(super) fn path(out: &mut String, ops: &[PathOp], paint: &Paint) {
    if ops.is_empty() {
        return;
    }
    out.push_str("<path d=\"");
    let point = |out: &mut String, p: Pt| {
        write!(out, "{} {}", number(p[0]), number(p[1])).ok();
    };
    for op in ops {
        match *op {
            PathOp::M(p) => {
                out.push('M');
                point(out, p);
            }
            PathOp::L(p) => {
                out.push('L');
                point(out, p);
            }
            PathOp::Q(a, p) => {
                out.push('Q');
                point(out, a);
                out.push(' ');
                point(out, p);
            }
            PathOp::C(a, b, p) => {
                out.push('C');
                point(out, a);
                out.push(' ');
                point(out, b);
                out.push(' ');
                point(out, p);
            }
            PathOp::Z => out.push('Z'),
        }
    }
    out.push_str("\" ");
    match paint {
        Paint::Fill { color, even_odd } => {
            out.push_str(&attr("fill", *color));
            if *even_odd {
                out.push_str(" fill-rule=\"evenodd\"");
            }
        }
        Paint::Stroke { color, width, dash } => {
            write!(out,r#"fill="none" {} stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,attr("stroke",*color),number(*width)).ok();
            if let Some([on, off]) = dash {
                write!(
                    out,
                    r#" stroke-dasharray="{} {}""#,
                    number(*on),
                    number(*off)
                )
                .ok();
            }
        }
    }
    out.push_str("/>");
}

/// Embed only inline image data, and leave decoding to Glint. A flip
/// affects the crop viewport too. The rounded corners stay in place.
pub(super) fn picture(
    out: &mut String,
    e: &Element,
    scene: &Scene,
    index: usize,
    dark: bool,
) -> bool {
    let Some(file) = e.file_id.as_ref().and_then(|id| scene.files.get(id)) else {
        return false;
    };
    if !matches!(
        file.mime_type.as_str(),
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/svg+xml"
    ) {
        return false;
    }
    let url = &file.data_url;
    let Some((info, data)) = url.split_once(',') else {
        return false;
    };
    let declared = info
        .split(';')
        .next()
        .and_then(|prefix| prefix.strip_prefix("data:"));
    if declared != Some(&file.mime_type)
        || data.is_empty()
        || url
            .bytes()
            .any(|b| matches!(b, b'"' | b'<' | b'>' | 0..=31 | b'&'))
    {
        return false;
    }
    let (w, h) = (e.width, e.height);
    let [sx, sy] = e.scale.unwrap_or([1., 1.]).map(f64::signum);
    let (x, y, sw, sh, iw, ih) = match &e.crop {
        Some(c)
            if c.width > 0. && c.height > 0. && c.natural_width > 0. && c.natural_height > 0. =>
        {
            (
                c.x,
                c.y,
                c.width,
                c.height,
                c.natural_width,
                c.natural_height,
            )
        }
        _ => (0., 0., w, h, w, h),
    };
    // Excalidraw's dark filter changes vector artwork but leaves photos
    // as they were. CSS functions on the SVG root would also tint photos.
    let filtered = dark && file.mime_type == "image/svg+xml";
    if filtered {
        write!(
            out,
            concat!(
                r#"<filter id="dark{}" color-interpolation-filters="sRGB"><feComponentTransfer>"#,
                r#"<feFuncR type="linear" slope="-0.86" intercept="0.93"/>"#,
                r#"<feFuncG type="linear" slope="-0.86" intercept="0.93"/>"#,
                r#"<feFuncB type="linear" slope="-0.86" intercept="0.93"/>"#,
                r#"</feComponentTransfer><feColorMatrix type="hueRotate" values="180"/></filter>"#,
                r#"<g filter="url(#dark{})">"#
            ),
            index, index
        )
        .ok();
    }
    write!(out,concat!(
        r#"<clipPath id="i{0}"><rect width="{1}" height="{2}" rx="{3}"/></clipPath>"#,
        r#"<g clip-path="url(#i{0})"><g transform="translate({4} {5}) scale({6} {7})">"#,
        r#"<svg width="{1}" height="{2}" viewBox="{8} {9} {10} {11}" preserveAspectRatio="none">"#,
        r#"<image width="{12}" height="{13}" preserveAspectRatio="none" xlink:href="{14}"/></svg></g></g>"#
    ),index,number(w),number(h),number(shape::corner_radius(w.min(h),e)),
      number(if sx<0.{w}else{0.}),number(if sy<0.{h}else{0.}), sx,sy,
      number(x),number(y),number(sw),number(sh),number(iw),number(ih),url).ok();
    if filtered {
        out.push_str("</g>");
    }
    true
}

/// The same missing-image sign and colors as the previous view.
pub(super) fn placeholder(out: &mut String, e: &Element, dark: bool) {
    let size = (e.width.min(e.height) * 0.4).min(100.);
    let bg = color::resolve("#e7e7e7", dark).css();
    let fg = color::resolve("#888888", dark).css();
    write!(out,concat!(
        r#"<rect width="{0}" height="{1}" fill="{2}"/><g transform="translate({3} {4}) scale({5})">"#,
        r#"<rect x="1" y="3" width="22" height="18" rx="2" fill="{6}"/>"#,
        r#"<circle cx="7" cy="9" r="2.25" fill="{2}"/><path d="M4 18v-2l4-4 3 3 5-5 4 4v4z" fill="{2}"/></g>"#
    ),number(e.width),number(e.height),bg,number((e.width-size)/2.),number((e.height-size)/2.),number(size/24.),fg).ok();
}
