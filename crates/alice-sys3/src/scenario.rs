//! Scenario bytecode loader and label/page call stack backed by `DriArchive`.

use crate::dri::DriArchive;
use alloc::vec::Vec;
use yaul::fs::cdfs::DirCache;

#[derive(Copy, Clone, Debug)]
struct StackFrame {
    is_page_call: bool,
    page: usize,
    addr: usize,
}

pub struct Scenario {
    adisk: DriArchive,
    page: usize,
    addr: usize,
    cmd_addr: usize,
    data: Vec<u8>,
    call_stack: Vec<StackFrame>,
}

impl Scenario {
    pub fn open(dir: &DirCache, file_name: &str) -> Option<Self> {
        let adisk = DriArchive::open(dir, file_name)?;
        let mut s = Self {
            adisk,
            page: 0,
            addr: 2,
            cmd_addr: 2,
            data: Vec::new(),
            call_stack: Vec::with_capacity(32),
        };
        if !s.page_jump(dir, 0, 2) {
            return None;
        }
        Some(s)
    }

    pub fn reopen(&mut self, dir: &DirCache, file_name: &str) {
        if let Some(arc) = DriArchive::open(dir, file_name) {
            self.adisk = arc;
        }
    }

    pub fn preload(&mut self, dir: &DirCache, on_progress: impl FnMut(usize, usize)) -> bool {
        self.adisk.preload_whole_file(dir, 512 * 1024, on_progress)
    }

    #[inline]
    pub fn page(&self) -> usize {
        self.page
    }

    #[inline]
    pub fn current_addr(&self) -> usize {
        self.addr
    }

    #[inline]
    pub fn cmd_addr(&self) -> usize {
        self.cmd_addr
    }

    #[inline]
    pub fn eof(&self) -> bool {
        self.addr >= self.data.len()
    }

    pub fn page_jump(&mut self, dir: &DirCache, page: usize, addr: usize) -> bool {
        if page != self.page || self.data.is_empty() {
            if !self.adisk.load_into(dir, page + 1, &mut self.data) {
                return false;
            }
        }
        self.page = page;
        self.addr = addr;
        self.cmd_addr = addr;
        true
    }

    #[inline]
    pub fn jump_to(&mut self, addr: usize) {
        self.addr = addr;
    }

    pub fn default_addr(&self) -> usize {
        if self.data.len() >= 2 {
            u16::from_le_bytes([self.data[0], self.data[1]]) as usize
        } else {
            2
        }
    }

    #[inline]
    pub fn fetch_command(&mut self) -> Option<u8> {
        if self.addr < 2 || self.addr >= self.data.len() {
            return None;
        }
        // Skip SysEng's "new style" marker on page 0.
        if self.page == 0
            && self.addr == 2
            && self.data.len() >= 5
            && &self.data[2..5] == b"REV"
        {
            self.addr = 5;
        }
        self.cmd_addr = self.addr;
        Some(self.getd())
    }

    pub fn get_syseng_string(&mut self, terminator: u8) -> Vec<u8> {
        let mut out = Vec::new();
        while !self.eof() {
            let mut c = self.getd();
            if c == terminator {
                break;
            }
            if c == b'\\' && !self.eof() {
                c = self.getd();
            }
            out.push(c);
            if crate::font::is_sjis_lead(c) && !self.eof() {
                let trail = self.getd();
                if crate::font::is_sjis_trail(trail) {
                    out.push(trail);
                } else {
                    self.ungetd();
                }
            }
        }
        out
    }

    pub fn skip_syseng_string(&mut self, terminator: u8) {
        while !self.eof() {
            let mut c = self.getd();
            if c == terminator {
                break;
            }
            if c == b'\\' && !self.eof() {
                c = self.getd();
            }
            if crate::font::is_sjis_lead(c) && !self.eof() {
                let _ = self.getd();
            }
        }
    }

    #[inline]
    pub fn clear_call_stack(&mut self) {
        self.call_stack.clear();
    }

    #[inline]
    pub fn getd(&mut self) -> u8 {
        if self.addr >= self.data.len() {
            return 0;
        }
        let b = self.data[self.addr];
        self.addr += 1;
        b
    }

    #[inline]
    pub fn ungetd(&mut self) {
        if self.addr > 0 {
            self.addr -= 1;
        }
    }

    #[inline]
    pub fn getw(&mut self) -> u16 {
        let lo = self.getd() as u16;
        let hi = self.getd() as u16;
        lo | (hi << 8)
    }

    pub fn label_call(&mut self, label: usize) {
        if label == 0 {
            if let Some(pos) = self.call_stack.iter().rposition(|f| !f.is_page_call) {
                let frame = self.call_stack.remove(pos);
                if frame.page == self.page {
                    self.addr = frame.addr;
                }
            }
        } else {
            self.call_stack.push(StackFrame {
                is_page_call: false,
                page: self.page,
                addr: self.addr,
            });
            self.addr = label;
        }
    }

    pub fn page_call(&mut self, dir: &DirCache, page: usize) {
        if page == 0 {
            if let Some(pos) = self.call_stack.iter().rposition(|f| f.is_page_call) {
                let frame = self.call_stack.remove(pos);
                let _ = self.page_jump(dir, frame.page, frame.addr);
            }
        } else {
            self.call_stack.push(StackFrame {
                is_page_call: true,
                page: self.page,
                addr: self.addr,
            });
            let _ = self.page_jump(dir, page, 2);
        }
    }

    pub fn label_stack_size(&self) -> u16 {
        self.call_stack.iter().filter(|f| !f.is_page_call).count() as u16
    }

    pub fn page_stack_size(&self) -> u16 {
        self.call_stack.iter().filter(|f| f.is_page_call).count() as u16
    }

    pub fn label_stack_pop(&mut self) {
        if let Some(pos) = self.call_stack.iter().rposition(|f| !f.is_page_call) {
            self.call_stack.remove(pos);
        }
    }

    pub fn page_stack_pop(&mut self) {
        if let Some(pos) = self.call_stack.iter().rposition(|f| f.is_page_call) {
            self.call_stack.remove(pos);
        }
    }

    pub fn label_stack_clear(&mut self) {
        self.call_stack.retain(|f| f.is_page_call);
    }

    pub fn page_stack_clear(&mut self) {
        self.call_stack.retain(|f| !f.is_page_call);
    }
}
