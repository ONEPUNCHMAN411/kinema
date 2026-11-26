//! A hand-written JSON Schema for the document.
//!
//! Agents need a schema they can trust, not prose. This is kept in step with the serde
//! model by hand; the `schema_is_internally_consistent` test catches the obvious drift.

use serde_json::{json, Value};

pub fn doc_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://github.com/ONEPUNCHMAN411/kinema/schema/doc-0.1.json",
        "title": "Kinema document",
        "type": "object",
        "required": ["fps", "comps"],
        "properties": {
            "schema": {"const": "kinema/1"},
            "version": {"type": "integer", "minimum": 0, "description": "bumped by every applied op"},
            "fps": {"$ref": "#/$defs/rational"},
            "comps": {
                "type": "object",
                "description": "composition id to comp",
                "additionalProperties": {"$ref": "#/$defs/comp"}
            },
            "instances": {"type": "object", "description": "which template each group of layers came from", "additionalProperties": {"type": "object", "required": ["template", "version", "comp", "layers"], "properties": {"template": {"type": "string"}, "version": {"type": "string"}, "comp": {"type": "string"}, "layers": {"type": "array", "items": {"type": "string"}}, "overrides": {}}}},
            "assets": {
                "type": "object",
                "additionalProperties": {"$ref": "#/$defs/asset"}
            },
            "look": {
                "type": "object",
                "description": "the project's design system: one accent, one scale, one pairing",
                "required": ["accent"],
                "properties": {
                    "accent": {"$ref": "#/$defs/colour"},
                    "scheme": {"enum": ["dark", "light"]},
                    "scale": {
                        "type": "object",
                        "properties": {
                            "base": {"type": "number", "exclusiveMinimum": 0},
                            "ratio": {"type": "number", "exclusiveMinimum": 1},
                            "steps": {"type": "integer", "minimum": 2, "maximum": 16}
                        }
                    },
                    "pairing": {"type": "string", "examples": ["editorial", "technical", "quiet"]}
                }
            }
        },
        "$defs": {
            "gradient": {
                "type": "object",
                "description": "a ramp, interpolated in linear light",
                "required": ["stops"],
                "properties": {
                    "kind": {"enum": ["linear", "radial"]},
                    "angle": {"type": "number", "description": "degrees; 0 runs left to right"},
                    "dither": {"type": "boolean", "description": "ordered dither, which breaks 8-bit banding"},
                    "stops": {
                        "type": "array",
                        "minItems": 2,
                        "items": {
                            "type": "object",
                            "required": ["at", "color"],
                            "properties": {
                                "at": {"type": "number", "minimum": 0, "maximum": 1},
                                "color": {"$ref": "#/$defs/colour"}
                            }
                        }
                    }
                }
            },
            "rational": {
                "type": "array", "minItems": 2, "maxItems": 2,
                "items": {"type": "integer"},
                "description": "frame rate as [num, den], e.g. [30000, 1001]"
            },
            "prop": {
                "oneOf": [
                    {"description": "constant"},
                    {"type": "object", "required": ["value"], "properties": {"value": {}}},
                    {"type": "object", "required": ["kf"], "properties": {
                        "kf": {"type": "array", "items": {"type": "array", "minItems": 2, "maxItems": 2,
                               "items": {"description": "[seconds, value]"}}},
                        "ease": {"type": "string", "examples": ["linear", "hold", "bezier(.2,.9,.1,1)"]}
                    }},
                    {"type": "object", "required": ["expr"], "properties": {"expr": {"type": "string"}}},
                    {"type": "object", "required": ["link"], "properties": {"link": {"type": "string",
                        "examples": ["comp:main/layer:src/opacity"]}}},
                    {"type": "object", "required": ["graph"], "properties": {"graph": {"type": "string"}}}
                ]
            },
            "comp": {
                "type": "object",
                "required": ["size", "duration", "layers"],
                "properties": {
                    "size": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "integer", "minimum": 1}},
                    "duration": {"type": "number", "exclusiveMinimum": 0, "description": "seconds"},
                    "shutter": {"type": "number", "minimum": 0, "maximum": 360, "description": "shutter angle in degrees; 180 is film default, 0 disables motion blur"},
                    "samples": {"type": "integer", "minimum": 2, "maximum": 64, "description": "subframe samples when shutter > 0"},
                    "look": {"type": "object", "description": "this comp's own look, the same shape as the document look; absent means the document look. Set with set-prop comp:<id>/look"},
                    "layers": {"type": "array", "items": {"$ref": "#/$defs/layer"}}
                }
            },
            "layer": {
                "type": "object",
                "required": ["id", "kind"],
                "properties": {
                    "id": {"type": "string", "pattern": "^[A-Za-z0-9_-]+$"},
                    "kind": {"enum": ["solid", "text", "shape", "image", "video", "audio", "comp", "adjustment"]},
                    "start": {"type": "number", "description": "seconds"},
                    "duration": {"type": "number", "description": "seconds"},
                    "transform": {
                        "type": "object",
                        "properties": {
                            "position": {"$ref": "#/$defs/prop"},
                            "scale": {"$ref": "#/$defs/prop"},
                            "rotation": {"$ref": "#/$defs/prop"},
                            "anchor": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}
                        }
                    },
                    "opacity": {"$ref": "#/$defs/prop"},
                    "blend": {"enum": ["normal", "screen", "multiply", "overlay", "add"]},
                    "solid": {"type": "object", "properties": {"color": {"$ref": "#/$defs/colour"}, "gradient": {"$ref": "#/$defs/gradient"}}},
                    "text": {
                        "type": "object",
                        "required": ["string", "size", "color"],
                        "properties": {
                            "string": {"type": "string"},
                            "size": {"type": "number", "exclusiveMinimum": 0},
                            "font": {"type": "string"},
                            "color": {"$ref": "#/$defs/colour"},
                            "weight": {"type": "integer"},
                            "italic": {"type": "boolean"},
                            "tracking": {"type": "number"},
                            "align": {"enum": ["left", "center", "right"]},
                            "line_height": {"type": "number", "exclusiveMinimum": 0, "description": "multiple of the size between baselines"},
                            "anim": {
                                "type": "object",
                                "required": ["type"],
                                "description": "staggered per-glyph entrance, on the layer's own clock",
                                "properties": {
                                    "type": {"enum": ["reveal", "rise"]},
                                    "stagger": {"type": "number", "minimum": 0, "description": "seconds between units"},
                                    "duration": {"type": "number", "exclusiveMinimum": 0, "description": "seconds per unit"},
                                    "unit": {"enum": ["char", "word", "line"]},
                                    "ease": {"type": "string", "examples": ["linear", "bezier(.2,.9,.1,1)"]},
                                    "distance": {"type": "number", "minimum": 0, "description": "pixels travelled by rise"}
                                }
                            }
                        }
                    },
                    "shape": {
                        "type": "object",
                        "required": ["size"],
                        "properties": {
                            "kind": {"enum": ["rect", "ellipse", "path"], "description": "rect and ellipse fill their size box; path is the points list below, filled non-zero and stroked as an outline"},
                            "size": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
                            "color": {"$ref": "#/$defs/colour", "description": "the fill; omit for a stroke-only shape"},
                            "radius": {"type": "number", "description": "a rect's corner radius, which rounds its fill and stroke; for a path, each corner is rounded by it, clamped to half the shorter edge beside the corner"},
                            "points": {"type": "array", "description": "path only: vertices as [x, y] in pixels from the layer box top-left; at least 2 (3 when closed and filled); a segment is straight unless a handle curves it; set whole with set-prop shape.points", "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}},
                            "handles": {"type": "array", "description": "path only: curve handles, one [in_x, in_y, out_x, out_y] per point or none ([] = straight); offsets in pixels relative to the point; the segment from point i to i+1 is a cubic Bezier when point i has a non-zero out handle or point i+1 a non-zero in handle, with control points p_i + out_i and p_(i+1) + in_(i+1); set whole with set-prop shape.handles", "items": {"type": "array", "minItems": 4, "maxItems": 4, "items": {"type": "number"}}},
                            "closed": {"type": "boolean", "description": "path only: join the last point back to the first; a closed path fills its polygon, and an open one fills as if closed"},
                            "gradient": {"$ref": "#/$defs/gradient"},
                            "stroke": {"type": "object", "description": "an outline centred on the edge; width 0 draws nothing", "properties": {
                                "width": {"type": "number", "minimum": 0, "description": "pixels"},
                                "color": {"$ref": "#/$defs/colour"},
                                "trim_start": {"type": "number", "minimum": 0, "maximum": 1},
                                "trim_end": {"type": "number", "minimum": 0, "maximum": 1, "description": "0 to 1 of the outline's length, clockwise from the top-left (an ellipse from its top)"},
                                "cap": {"enum": ["butt", "round"]}
                            }}
                        }
                    },
                    "mattes": {"type": "object", "properties": {
                        "alpha": {"type": "string"}, "luma": {"type": "string"}}},
                    "modifiers": {"type": "array", "items": {"type": "object", "required": ["type"],
                        "properties": {"type": {"type": "string"}}}},
                    "source": {"type": "string", "description": "asset id for image, video and audio layers; the comp id for comp layers"},
                    "media": {"type": "object", "description": "playback options for image and video layers", "properties": {
                        "offset": {"type": "number", "description": "seconds into the clip at the layer's first frame"},
                        "fit": {"enum": ["contain", "cover", "fill", "none"]},
                        "speed": {"type": "number", "exclusiveMinimum": 0},
                        "loop": {"type": "boolean"},
                        "time": {"description": "keyframable source seconds as a function of layer-local time; when present it replaces offset and speed (reverse, freeze and ramps)"}}},
                    "audio": {"type": "object", "description": "the clip an audio layer plays", "properties": {
                        "role": {"enum": ["dialogue", "bed", "sfx"]},
                        "gain_db": {"type": "number"},
                        "fade_in": {"type": "number", "minimum": 0},
                        "fade_out": {"type": "number", "minimum": 0},
                        "offset": {"type": "number", "description": "seconds into the file at the layer's start"}}},
                    "masks": {"type": "array", "items": {"type": "object", "required": ["id", "shape"], "properties": {
                        "id": {"type": "string"},
                        "shape": {"type": "object", "required": ["type"], "properties": {"type": {"enum": ["rect", "ellipse", "path"]}}},
                        "mode": {"enum": ["add", "subtract", "intersect", "difference"]},
                        "position": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
                        "opacity": {"type": "number", "minimum": 0, "maximum": 1},
                        "feather": {"type": "number", "minimum": 0},
                        "expansion": {"type": "number"},
                        "invert": {"type": "boolean"}}}}
                }
            },
            "asset": {
                "type": "object",
                "required": ["id", "kind", "path"],
                "properties": {
                    "id": {"type": "string"},
                    "kind": {"enum": ["image", "video", "audio", "font", "model", "hdri", "compose"]},
                    "path": {"type": "string"},
                    "digest": {"type": "string", "description": "blake3 of the file"},
                    "licence": {"$ref": "#/$defs/licence"},
                    "compose": {"$ref": "#/$defs/compose"},
                    "tier": {"enum": ["hero", "mid", "background"], "description": "quality tier: budgets and the ASSET-TIER frame-share check read it"}
                }
            },
            "compose": {
                "type": "object",
                "description": "a composition baked to a PNG sequence with alpha; a video layer samples it by time",
                "required": ["entry", "comp", "fps", "frames", "width", "height", "bake_dir"],
                "properties": {
                    "entry": {"type": "string", "description": "entry module, relative to the project"},
                    "comp": {"type": "string"},
                    "props": {"type": "object"},
                    "fps": {"type": "number", "exclusiveMinimum": 0},
                    "frames": {"type": "integer", "minimum": 1},
                    "width": {"type": "integer", "minimum": 1},
                    "height": {"type": "integer", "minimum": 1},
                    "bake_dir": {"type": "string", "description": "bake directory, relative to the project"},
                    "source_digest": {"type": "string"},
                    "props_digest": {"type": "string"},
                    "manifest_digest": {"type": "string", "description": "blake3 of the bake's manifest.json"}
                }
            },
            "licence": {
                "type": "object",
                "required": ["spdx", "source_url", "author", "retrieved_at"],
                "description": "never guessed; `unknown` blocks a release render",
                "properties": {
                    "spdx": {"type": "string", "examples": ["CC0-1.0", "CC-BY-4.0", "OFL-1.1", "MIT", "unknown"]},
                    "source_url": {"type": "string"},
                    "author": {"type": "string"},
                    "retrieved_at": {"type": "string"},
                    "attribution_required": {"type": "boolean"},
                    "commercial_ok": {"type": "boolean"},
                    "derivatives_ok": {"type": "boolean"},
                    "share_alike": {"type": "boolean"},
                    "model_release": {"type": "boolean"},
                    "credit": {"type": "string", "description": "the credit text when the licence requires attribution"}
                }
            },
            "colour": {
                "type": "string",
                "pattern": "^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$"
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_is_a_valid_object() {
        let s = doc_schema();
        assert_eq!(s["type"], "object");
        for def in [
            "rational", "prop", "comp", "layer", "asset", "licence", "colour",
        ] {
            assert!(s["$defs"].get(def).is_some(), "missing $defs/{def}");
        }
    }

    #[test]
    fn starter_document_satisfies_required_fields() {
        let doc = crate::Doc::starter();
        let v = serde_json::to_value(&doc).unwrap();
        for key in doc_schema()["required"].as_array().unwrap() {
            assert!(
                v.get(key.as_str().unwrap()).is_some(),
                "starter missing {key}"
            );
        }
        assert_eq!(v["schema"], "kinema/1");
    }
}
