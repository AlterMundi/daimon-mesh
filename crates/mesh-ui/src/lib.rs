//! IO-free preview surfaces for daimon-mesh.
//!
//! Two projections of one preview: an A2UI v1.0 Basic Catalog surface
//! (preview image, plain-language summary, open-viewer action) and a
//! standalone viewer page using `<model-viewer>` that shows the GLB with
//! its anchors as labelled hotspots. Both are plain strings/values; the
//! runtime writes them beside the GLB so a daimon can publish the folder
//! through its Home.

use serde_json::{json, Value};

/// A2UI Basic Catalog identifier used across the tribe's surfaces.
pub const CATALOG: &str = "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

/// Pinned `<model-viewer>` release (Apache-2.0, loaded by the viewer page).
pub const MODEL_VIEWER_URL: &str =
    "https://ajax.googleapis.com/ajax/libs/model-viewer/4.0.0/model-viewer.min.js";

/// One anchor to show.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchorView {
    /// Node name.
    pub name: String,
    /// glTF position (Y up).
    pub position: [f64; 3],
}

/// Everything a preview shows. File names are relative to the viewer page.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewView {
    /// Display title (usually the GLB stem).
    pub title: String,
    /// GLB file name beside the page.
    pub glb_file: String,
    /// Preview PNG file name beside the page.
    pub png_file: String,
    /// Viewer page file name.
    pub viewer_file: String,
    /// Triangle count, when known.
    pub tris: Option<u64>,
    /// Anchors with known positions.
    pub anchors: Vec<AnchorView>,
    /// Names of anchors without known positions (kept from the input).
    pub other_anchors: Vec<String>,
    /// `es` or `en`.
    pub lang: String,
}

struct Labels {
    heading: &'static str,
    tris: &'static str,
    anchors: &'static str,
    none: &'static str,
    open: &'static str,
    alt: &'static str,
}

fn labels(lang: &str) -> Labels {
    if lang.starts_with("en") {
        Labels {
            heading: "3D piece",
            tris: "triangles",
            anchors: "Anchors",
            none: "no anchors",
            open: "Open 3D viewer",
            alt: "Preview render of",
        }
    } else {
        Labels {
            heading: "Pieza 3D",
            tris: "triángulos",
            anchors: "Anclajes",
            none: "sin anclajes",
            open: "Abrir visor 3D",
            alt: "Vista previa de",
        }
    }
}

/// Escapes Markdown punctuation so Basic Catalog text stays literal.
pub fn literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if "!#$%&()*+,./:;<=>?@[]\\^`_{|}~-".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn summary(view: &PreviewView, l: &Labels) -> String {
    let mut names: Vec<&str> = view.anchors.iter().map(|a| a.name.as_str()).collect();
    names.extend(view.other_anchors.iter().map(String::as_str));
    let anchors = if names.is_empty() {
        l.none.to_owned()
    } else {
        format!("{}: {}", l.anchors, names.join(", "))
    };
    match view.tris {
        Some(t) => format!("{t} {} · {anchors}", l.tris),
        None => anchors,
    }
}

/// A2UI v1.0 messages for the preview surface.
pub fn a2ui_surface(view: &PreviewView, surface_id: &str) -> Value {
    let l = labels(&view.lang);
    json!([{ "version": "1.0", "createSurface": {
        "surfaceId": surface_id,
        "catalogId": CATALOG,
        "sendDataModel": false,
        "dataModel": {},
        "components": [
            {"id": "root", "component": "Column",
             "children": ["heading", "preview", "summary", "open"]},
            {"id": "heading", "component": "Text",
             "text": literal(&format!("{} · {}", l.heading, view.title))},
            {"id": "preview", "component": "Image", "url": view.png_file,
             "altText": format!("{} {}", l.alt, view.title)},
            {"id": "summary", "component": "Text", "text": literal(&summary(view, &l))},
            {"id": "open", "component": "Button", "child": "openLabel",
             "action": {"functionCall": {"@call": "openUrl", "args": {"url": view.viewer_file}}}},
            {"id": "openLabel", "component": "Text", "text": l.open}
        ]
    }}])
}

/// Standalone viewer page (model-viewer) with anchor hotspots.
pub fn viewer_html(view: &PreviewView) -> String {
    let l = labels(&view.lang);
    let lang = if view.lang.starts_with("en") {
        "en"
    } else {
        "es"
    };
    let mut hotspots = String::new();
    for (index, anchor) in view.anchors.iter().enumerate() {
        let [x, y, z] = anchor.position;
        hotspots.push_str(&format!(
            "      <button class=\"hotspot\" slot=\"hotspot-{index}\" data-position=\"{x} {y} {z}\" \
             aria-label=\"{name}\"><span>{name}</span></button>\n",
            name = html_escape(&anchor.name)
        ));
    }
    format!(
        r#"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<script type="module" src="{mv}"></script>
<style>
  :root {{ color-scheme: light dark; font-family: system-ui, sans-serif; }}
  body {{ margin: 0; display: grid; grid-template-rows: auto 1fr; height: 100vh; }}
  header {{ padding: .6rem 1rem; }}
  h1 {{ font-size: 1.1rem; margin: 0; }}
  p {{ margin: .2rem 0 0; opacity: .8; font-size: .9rem; }}
  model-viewer {{ width: 100%; height: 100%; background: #d6d8dc; }}
  .hotspot {{ background: #1ab8e8; border: 2px solid #fff; border-radius: 999px;
             width: 14px; height: 14px; padding: 0; position: relative; }}
  .hotspot span {{ position: absolute; left: 18px; top: -4px; white-space: nowrap;
                  background: rgba(0,0,0,.7); color: #fff; font-size: 11px;
                  padding: 1px 5px; border-radius: 4px; }}
</style>
</head>
<body>
<header><h1>{heading} · {title}</h1><p>{summary}</p></header>
<model-viewer src="{glb}" poster="{png}" alt="{alt} {title}" camera-controls
  shadow-intensity="0.6" exposure="1.0" interaction-prompt="none">
{hotspots}</model-viewer>
</body>
</html>
"#,
        title = html_escape(&view.title),
        mv = MODEL_VIEWER_URL,
        heading = l.heading,
        summary = html_escape(&summary(view, &l)),
        glb = html_escape(&view.glb_file),
        png = html_escape(&view.png_file),
        alt = l.alt,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(lang: &str) -> PreviewView {
        PreviewView {
            title: "moia-rib-m.low".into(),
            glb_file: "moia-rib-m.low.glb".into(),
            png_file: "moia-rib-m.low.preview.png".into(),
            viewer_file: "moia-rib-m.low.viewer.html".into(),
            tris: Some(400),
            anchors: vec![AnchorView {
                name: "anchor_top".into(),
                position: [0.0, 3.1, 0.0],
            }],
            other_anchors: vec!["anchor_floor_l".into()],
            lang: lang.into(),
        }
    }

    #[test]
    fn surface_is_basic_catalog_v1() {
        let s = a2ui_surface(&view("es"), "mesh-preview");
        let create = &s[0]["createSurface"];
        assert_eq!(s[0]["version"], json!("1.0"));
        assert_eq!(create["catalogId"], json!(CATALOG));
        let components = create["components"].as_array().expect("components");
        assert!(components.iter().any(|c| c["component"] == json!("Image")));
        let summary = components
            .iter()
            .find(|c| c["id"] == json!("summary"))
            .expect("summary");
        assert!(summary["text"]
            .as_str()
            .expect("text")
            .contains("triángulos"));
    }

    #[test]
    fn english_labels() {
        let s = a2ui_surface(&view("en"), "x");
        assert!(s.to_string().contains("Open 3D viewer"));
    }

    #[test]
    fn viewer_has_hotspots_and_escapes() {
        let mut v = view("es");
        v.title = "<b>".into();
        let html = viewer_html(&v);
        assert!(html.contains("slot=\"hotspot-0\""));
        assert!(html.contains("data-position=\"0 3.1 0\""));
        assert!(html.contains("&lt;b&gt;"));
        assert!(!html.contains("<b>"));
        assert!(html.contains(MODEL_VIEWER_URL));
    }

    #[test]
    fn literal_escapes_markdown() {
        assert_eq!(literal("a_b.c"), "a\\_b\\.c");
    }
}
