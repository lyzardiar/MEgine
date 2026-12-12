#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Error, Exception, IntoJs, Value};

/// Authored values on an attached SortingGroup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortingGroupState {
    pub enabled: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    pub sort_at_root: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortingGroupWrite {
    Enabled(bool),
    Layer(String),
    Order(i32),
    SortAtRoot(bool),
}

// The shared state and commands above are also used by the browser host.
// Only the native dispatcher converts them to and from QuickJS values.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) enum SortingGroupField { Enabled, Layer, Order, SortAtRoot }

#[cfg(not(target_arch = "wasm32"))]
impl SortingGroupField {
    pub fn getter(op: &str) -> Option<Self> {
        match op {
            "getSortingGroupEnabled" => Some(Self::Enabled),
            "getSortingGroupLayer" => Some(Self::Layer),
            "getSortingGroupOrder" => Some(Self::Order),
            "getSortingGroupSortAtRoot" => Some(Self::SortAtRoot),
            _ => None,
        }
    }

    pub fn setter(op: &str) -> Option<Self> {
        match op {
            "setSortingGroupEnabled" => Some(Self::Enabled),
            "setSortingGroupLayer" => Some(Self::Layer),
            "setSortingGroupOrder" => Some(Self::Order),
            "setSortingGroupSortAtRoot" => Some(Self::SortAtRoot),
            _ => None,
        }
    }

    pub fn read<'js>(self, ctx: &Ctx<'js>, state: &SortingGroupState) -> rquickjs::Result<Value<'js>> {
        match self {
            Self::Enabled => state.enabled.into_js(ctx),
            Self::Layer => state.sorting_layer.as_str().into_js(ctx),
            Self::Order => state.order_in_layer.into_js(ctx),
            Self::SortAtRoot => state.sort_at_root.into_js(ctx),
        }
    }

    pub fn read_pending<'js>(self, ctx: &Ctx<'js>, write: &SortingGroupWrite) -> Option<rquickjs::Result<Value<'js>>> {
        Some(match (self, write) {
            (Self::Enabled, SortingGroupWrite::Enabled(value)) | (Self::SortAtRoot, SortingGroupWrite::SortAtRoot(value)) => value.into_js(ctx),
            (Self::Layer, SortingGroupWrite::Layer(value)) => value.as_str().into_js(ctx),
            (Self::Order, SortingGroupWrite::Order(value)) => value.into_js(ctx),
            _ => return None,
        })
    }

    pub fn write(self, ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<SortingGroupWrite> {
        let flag = || value.as_bool().ok_or_else(|| Exception::throw_type(ctx, "SortingGroup flag must be a boolean"));
        Ok(match self {
            Self::Enabled => SortingGroupWrite::Enabled(flag()?),
            Self::Layer => {
                let layer = value.as_string().ok_or_else(|| Exception::throw_type(ctx, "SortingGroup layer must be a string"))?;
                let too_long_or_blank = || Exception::throw_range(ctx, "SortingGroup layer must be nonblank and 1..=64 UTF-8 bytes");
                let utf8 = layer.clone().to_cstring()?.validate().map_err(|error| match error {
                    Error::Utf8(_) => too_long_or_blank(),
                    error => error,
                })?;
                let layer = utf8.as_str();
                if layer.trim().is_empty() || layer.len() > 64 { return Err(too_long_or_blank()); }
                SortingGroupWrite::Layer(layer.to_owned())
            }
            Self::Order => {
                let order = value.as_number().ok_or_else(|| Exception::throw_type(ctx, "SortingGroup order must be a number"))?;
                if !order.is_finite() { return Err(Exception::throw_range(ctx, "SortingGroup order must be finite")); }
                // Rust's float-to-int cast truncates toward zero and saturates at the i32 bounds.
                SortingGroupWrite::Order(order as i32)
            }
            Self::SortAtRoot => SortingGroupWrite::SortAtRoot(flag()?),
        })
    }
}
