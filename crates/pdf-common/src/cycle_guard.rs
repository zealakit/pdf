use crate::error::PdfWasmError;

pub struct ObjGraphGuard {
    visited: Vec<(u32, u16)>,
    max_depth: usize,
}

impl ObjGraphGuard {
    pub fn new(max_depth: usize) -> Self {
        Self {
            visited: Vec::new(),
            max_depth,
        }
    }

    pub fn enter(&mut self, obj_num: u32, gen_num: u16, depth: usize) -> Result<(), PdfWasmError> {
        if depth > self.max_depth {
            return Err(PdfWasmError::circular_reference(obj_num, gen_num));
        }
        let key = (obj_num, gen_num);
        if self.visited.contains(&key) {
            return Err(PdfWasmError::circular_reference(obj_num, gen_num));
        }
        self.visited.push(key);
        Ok(())
    }
}
