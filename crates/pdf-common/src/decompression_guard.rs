use crate::error::PdfWasmError;

pub struct BoundedWriter<'a> {
    pub out: Vec<u8>,
    stream_limit: usize,
    total_limit: usize,
    total_decompressed: &'a mut usize,
}

impl<'a> BoundedWriter<'a> {
    pub fn new(
        stream_limit: usize,
        total_limit: usize,
        total_decompressed: &'a mut usize,
    ) -> Self {
        Self {
            out: Vec::new(),
            stream_limit,
            total_limit,
            total_decompressed,
        }
    }

    pub fn push_bytes(&mut self, chunk: &[u8]) -> Result<(), PdfWasmError> {
        let next_stream = self.out.len().saturating_add(chunk.len());
        if next_stream > self.stream_limit {
            return Err(PdfWasmError::decompression_bomb(next_stream, self.stream_limit));
        }
        let next_total = self.total_decompressed.saturating_add(chunk.len());
        if next_total > self.total_limit {
            return Err(PdfWasmError::decompression_bomb(next_total, self.total_limit));
        }
        self.out.extend_from_slice(chunk);
        *self.total_decompressed = next_total;
        Ok(())
    }
}
