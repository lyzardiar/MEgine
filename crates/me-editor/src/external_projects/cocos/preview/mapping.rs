use super::{Value, Vec2, number, unsigned};

#[derive(Debug, Clone)]
pub(super) enum Mapping {
    Simple,
    // Polygon coordinates live in this layer's unrotated local UV space.
    Clipped(Vec<Vec2>),
    Sliced {
        x: Axis,
        y: Axis,
    },
    Bar {
        vertical: bool,
        start: f32,
        end: f32,
    },
}

#[derive(Debug, Clone)]
pub(super) struct Axis {
    dst: [f32; 2],
    src: [f32; 2],
}

type MappingError = (&'static str, &'static str);

impl Axis {
    fn new(size: f32, source: f32, low: f32, high: f32) -> Result<Self, MappingError> {
        let edges = low + high;
        if !edges.is_finite() || low < 0.0 || high < 0.0 || edges > source {
            return Err(("_spriteFrame", "Invalid sliced SpriteFrame borders"));
        }
        // Creator shrinks both borders proportionally when the center collapses.
        let dst = if edges >= size {
            [low / edges; 2]
        } else {
            [low / size, 1.0 - high / size]
        };
        Ok(Self {
            dst,
            src: [low / source, 1.0 - high / source],
        })
    }

    fn map(&self, t: f32) -> f32 {
        let [a, b] = self.dst;
        let [u, v] = self.src;
        if t < a {
            t / a * u
        } else if t < b {
            u + (t - a) / (b - a) * (v - u)
        } else if b < 1.0 {
            v + (t - b) / (1.0 - b) * (1.0 - v)
        } else {
            1.0
        }
    }
}

impl Mapping {
    pub(super) fn new(
        raw: &Value,
        meta: &Value,
        size: Vec2,
        source: Vec2,
    ) -> Result<Option<Self>, MappingError> {
        let border = |key| number(meta, key, 0.0);
        Ok(Some(match unsigned(raw, "_type", 0) {
            1 => Self::Sliced {
                x: Axis::new(
                    size.x,
                    source.x,
                    border("borderLeft"),
                    border("borderRight"),
                )?,
                y: Axis::new(
                    size.y,
                    source.y,
                    border("borderBottom"),
                    border("borderTop"),
                )?,
            },
            3 => {
                let origin = number(raw, "_fillStart", 0.0);
                let limit = origin + number(raw, "_fillRange", 0.0);
                if !origin.is_finite() || !limit.is_finite() {
                    return Err(("_fillRange", "Sprite fill range exceeds preview precision"));
                }
                let start = origin.min(limit).clamp(0.0, 1.0);
                let end = origin.max(limit).clamp(0.0, 1.0);
                if start == end {
                    return Ok(None);
                }
                Self::Bar {
                    vertical: unsigned(raw, "_fillType", 0) == 1,
                    start,
                    end,
                }
            }
            _ => Self::Simple,
        }))
    }

    // Coordinates are bottom-up until the rasterizer samples the top-down image.
    pub(super) fn uv(&self, u: f32, v: f32) -> Option<(f32, f32)> {
        match *self {
            Self::Simple => Some((u, v)),
            Self::Clipped(ref polygon) => {
                // Half-open crossing test counts a shared endpoint once.
                // Evaluate intersections in double precision for thin layers.
                let mut a = *polygon.last()?;
                let mut inside = false;
                for &b in polygon {
                    if (a.y > v) != (b.y > v) {
                        let t = (f64::from(v) - f64::from(a.y)) / (f64::from(b.y) - f64::from(a.y));
                        let x = f64::from(a.x) + t * (f64::from(b.x) - f64::from(a.x));
                        inside ^= f64::from(u) < x;
                    }
                    a = b;
                }
                inside.then_some((u, v))
            }
            Self::Sliced { ref x, ref y } => Some((x.map(u), y.map(v))),
            Self::Bar {
                vertical,
                start,
                end,
            } => {
                let t = if vertical { v } else { u };
                (start..end).contains(&t).then_some((u, v))
            }
        }
    }
}
