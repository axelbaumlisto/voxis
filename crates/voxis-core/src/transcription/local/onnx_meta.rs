//! Minimal ONNX protobuf metadata reader (no `ort`/`prost` dependency).
//!
//! Only enough of the ONNX wire format is decoded to find the encoder graph's
//! input tensor shapes:
//!
//! `ModelProto.graph` (7) → `GraphProto.input` (11) → `ValueInfoProto.type`
//! (2) → `TypeProto.tensor_type` (1) → `TensorShapeProto.dim` (2→1,
//! repeated) → `Dimension.dim_value` (1).
//!
//! The result is the feature dimension of the first 3-D encoder input
//! `[batch, features, time]` whose second dimension is a concrete value in
//! `1..=1024`. Anything else (symbolic dims, other layouts, truncated or
//! corrupt files) yields `None` so callers can fall back to the default.

use std::path::Path;

/// Maximum plausible feature dimension accepted from graph metadata.
const MAX_FEATURE_DIM: u64 = 1024;

/// Detect the encoder feature dimension from an ONNX file on disk.
///
/// Returns `None` on any I/O, parse, or layout mismatch.
pub(crate) fn detect_feature_dim(path: &Path) -> Option<u32> {
    let bytes = std::fs::read(path).ok()?;
    parse_feature_dim(&bytes)
}

/// Parse a serialized ONNX `ModelProto` and extract the expected feature dim.
pub(crate) fn parse_feature_dim(bytes: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(bytes);
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 7 && wire == 2 {
            let graph = cursor.read_len()?;
            if let Some(dim) = parse_graph(graph) {
                return Some(dim);
            }
        } else {
            cursor.skip(wire)?;
        }
    }
    None
}

fn parse_graph(bytes: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(bytes);
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 11 && wire == 2 {
            let value_info = cursor.read_len()?;
            if let Some(shape) = parse_value_info(value_info) {
                if let Some(dim) = feature_dim_from_shape(&shape) {
                    return Some(dim);
                }
            }
        } else {
            cursor.skip(wire)?;
        }
    }
    None
}

fn parse_value_info(bytes: &[u8]) -> Option<Vec<Option<u64>>> {
    let mut cursor = Cursor::new(bytes);
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 2 && wire == 2 {
            let type_proto = cursor.read_len()?;
            return parse_type_proto(type_proto);
        }
        cursor.skip(wire)?;
    }
    None
}

fn parse_type_proto(bytes: &[u8]) -> Option<Vec<Option<u64>>> {
    let mut cursor = Cursor::new(bytes);
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 1 && wire == 2 {
            let tensor_type = cursor.read_len()?;
            return parse_tensor_type(tensor_type);
        }
        cursor.skip(wire)?;
    }
    None
}

fn parse_tensor_type(bytes: &[u8]) -> Option<Vec<Option<u64>>> {
    let mut cursor = Cursor::new(bytes);
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 2 && wire == 2 {
            let shape = cursor.read_len()?;
            return parse_shape(shape);
        }
        cursor.skip(wire)?;
    }
    None
}

fn parse_shape(bytes: &[u8]) -> Option<Vec<Option<u64>>> {
    let mut cursor = Cursor::new(bytes);
    let mut dims = Vec::new();
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        if field == 1 && wire == 2 {
            let dim = cursor.read_len()?;
            dims.push(parse_dimension(dim)?);
        } else {
            cursor.skip(wire)?;
        }
    }
    Some(dims)
}

/// Decode one `TensorShapeProto.Dimension`: `Some(Some(v))` for a concrete
/// `dim_value`, `Some(None)` for a symbolic `dim_param` (or empty message).
fn parse_dimension(bytes: &[u8]) -> Option<Option<u64>> {
    let mut cursor = Cursor::new(bytes);
    let mut dim_value = None;
    while !cursor.is_empty() {
        let (field, wire) = cursor.read_key()?;
        match (field, wire) {
            (1, 0) => dim_value = Some(cursor.read_varint()?),
            // dim_param (field 2) or unknown fields: symbolic dim -> None.
            _ => cursor.skip(wire)?,
        }
    }
    Some(dim_value)
}

fn feature_dim_from_shape(shape: &[Option<u64>]) -> Option<u32> {
    if shape.len() != 3 {
        return None;
    }
    let dim = (*shape.get(1)?)?;
    if (1..=MAX_FEATURE_DIM).contains(&dim) {
        Some(dim as u32)
    } else {
        None
    }
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.buf.len()
    }

    fn read_varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        let mut shift = 0u32;
        loop {
            if self.pos >= self.buf.len() || shift >= 64 {
                return None;
            }
            let byte = self.buf[self.pos];
            self.pos += 1;
            if shift == 63 && byte > 1 {
                return None;
            }
            value |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
        }
    }

    fn read_key(&mut self) -> Option<(u32, u8)> {
        let key = self.read_varint()?;
        let field = (key >> 3) as u32;
        let wire = (key & 7) as u8;
        if field == 0 || field > u32::MAX >> 3 {
            return None;
        }
        Some((field, wire))
    }

    fn read_len(&mut self) -> Option<&'a [u8]> {
        let len = self.read_varint()?;
        let len = usize::try_from(len).ok()?;
        let end = self.pos.checked_add(len)?;
        if end > self.buf.len() {
            return None;
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    fn skip(&mut self, wire: u8) -> Option<()> {
        match wire {
            0 => {
                self.read_varint()?;
                Some(())
            }
            1 => self.advance(8),
            2 => {
                self.read_len()?;
                Some(())
            }
            5 => self.advance(4),
            _ => None,
        }
    }

    fn advance(&mut self, n: usize) -> Option<()> {
        let end = self.pos.checked_add(n)?;
        if end > self.buf.len() {
            return None;
        }
        self.pos = end;
        Some(())
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    pub(crate) fn varint(out: &mut Vec<u8>, mut value: u64) {
        loop {
            let byte = (value & 0x7f) as u8;
            value >>= 7;
            if value == 0 {
                out.push(byte);
                break;
            }
            out.push(byte | 0x80);
        }
    }

    pub(crate) fn key(out: &mut Vec<u8>, field: u64, wire: u8) {
        varint(out, (field << 3) | wire as u64);
    }

    pub(crate) fn len_field(out: &mut Vec<u8>, field: u64, payload: &[u8]) {
        key(out, field, 2);
        varint(out, payload.len() as u64);
        out.extend_from_slice(payload);
    }

    /// Encode a `ValueInfoProto` with a tensor shape `dims`
    /// (`Some(v)` = concrete dim, `None` = symbolic dim).
    pub(crate) fn value_info_with_shape(dims: &[Option<i64>]) -> Vec<u8> {
        let mut shape = Vec::new();
        for dim in dims {
            let mut dimension = Vec::new();
            match dim {
                Some(value) => {
                    key(&mut dimension, 1, 0);
                    varint(&mut dimension, *value as u64);
                }
                None => {
                    key(&mut dimension, 2, 2);
                    varint(&mut dimension, 1);
                    dimension.extend_from_slice(b"T");
                }
            }
            len_field(&mut shape, 1, &dimension);
        }

        let mut tensor_type = Vec::new();
        // elem_type = FLOAT (1)
        key(&mut tensor_type, 1, 0);
        varint(&mut tensor_type, 1);
        len_field(&mut tensor_type, 2, &shape);

        let mut type_proto = Vec::new();
        len_field(&mut type_proto, 1, &tensor_type);

        let mut value_info = Vec::new();
        len_field(&mut value_info, 1, b"audio_signal");
        len_field(&mut value_info, 2, &type_proto);
        value_info
    }

    /// Encode minimal `ModelProto` bytes with one graph input of shape `dims`.
    pub(crate) fn model_with_input_shape(dims: &[Option<i64>]) -> Vec<u8> {
        let value_info = value_info_with_shape(dims);
        let mut graph = Vec::new();
        len_field(&mut graph, 11, &value_info);

        let mut model = Vec::new();
        // ir_version = 8
        key(&mut model, 1, 0);
        varint(&mut model, 8);
        len_field(&mut model, 7, &graph);
        model
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::model_with_input_shape;
    use super::*;

    fn parse_dims(dims: &[Option<i64>]) -> Option<u32> {
        parse_feature_dim(&model_with_input_shape(dims))
    }

    #[test]
    fn detects_64_and_80_from_three_dim_inputs() {
        assert_eq!(parse_dims(&[Some(1), Some(64), None]), Some(64));
        assert_eq!(parse_dims(&[Some(1), Some(80), None]), Some(80));
        // Fully static shape works too.
        assert_eq!(parse_dims(&[Some(1), Some(64), Some(500)]), Some(64));
    }

    #[test]
    fn rejects_symbolic_or_out_of_range_feature_dims() {
        assert_eq!(parse_dims(&[Some(1), None, None]), None);
        assert_eq!(parse_dims(&[Some(1), Some(0), None]), None);
        assert_eq!(parse_dims(&[Some(1), Some(1025), None]), None);
        assert_eq!(parse_dims(&[Some(1), Some(2048), None]), None);
        // Only 3-D [batch, features, time] inputs are considered.
        assert_eq!(parse_dims(&[Some(1), Some(64)]), None);
        assert_eq!(parse_dims(&[Some(1), Some(64), Some(10), Some(1)]), None);
    }

    #[test]
    fn garbage_or_truncated_bytes_yield_none() {
        assert_eq!(parse_feature_dim(b"not protobuf"), None);
        assert_eq!(parse_feature_dim(&[]), None);
        let full = model_with_input_shape(&[Some(1), Some(64), None]);
        assert_eq!(parse_feature_dim(&full[..full.len() / 2]), None);
        // Valid wire format but no graph / wrong graph field.
        let mut model = Vec::new();
        model.push((1 << 3) | 0);
        model.push(8);
        assert_eq!(parse_feature_dim(&model), None);
    }

    #[test]
    fn skips_unknown_fields_and_finds_later_inputs() {
        use super::test_support::{key, len_field, value_info_with_shape};
        let mut graph = Vec::new();
        // Unknown field 2 (name) with non-empty bytes, must be skipped.
        len_field(&mut graph, 2, b"encoder");
        // A 1-D length input is skipped (not a 3-D feature input).
        len_field(&mut graph, 11, &value_info_with_shape(&[Some(1)]));
        // A 2-D input is skipped as well.
        len_field(&mut graph, 11, &value_info_with_shape(&[Some(1), Some(64)]));
        // Finally the 3-D audio input [1, 80, T].
        len_field(
            &mut graph,
            11,
            &value_info_with_shape(&[Some(1), Some(80), None]),
        );

        let mut model = Vec::new();
        key(&mut model, 1, 0);
        super::test_support::varint(&mut model, 8);
        len_field(&mut model, 7, &graph);
        assert_eq!(parse_feature_dim(&model), Some(80));
    }

    #[test]
    fn real_gigaam_encoder_is_detected_as_64_when_available() {
        let path = Path::new("/tmp/g0b-models/gigaam/encoder.int8.onnx");
        if !path.exists() {
            eprintln!("skipping: {} is not available", path.display());
            return;
        }
        assert_eq!(detect_feature_dim(path), Some(64));
    }
}
