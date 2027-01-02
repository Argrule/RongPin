use crate::media::Photo;
use std::sync::Arc;

pub const LIMITS: [usize; 4] = [0, 1, 5, 10];
const BUDGET: usize = 75_000_000;

// Photos are shared with pins. Count the last closed pin once, even when
// it is also in the list. Only the limit is persisted, never image data.
pub struct History {
    pub photos: Vec<Photo>,
    pub closed: Option<Photo>,
    pub limit: usize,
}

impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            photos: Vec::new(),
            closed: None,
            limit,
        }
    }
    pub fn clear(&mut self) {
        self.photos.clear();
        self.closed = None;
    }
    pub fn resize(&mut self, limit: usize) {
        self.limit = limit;
        self.trim(BUDGET);
    }
    pub fn remember(&mut self, src: Photo) {
        if self.limit == 0 || src.len() > BUDGET {
            return;
        }
        self.photos.retain(|s| !Arc::ptr_eq(s, &src) && s != &src);
        self.photos.insert(0, src);
        self.trim(BUDGET);
    }
    pub fn recoverable(&mut self, src: Photo) {
        self.closed = (self.limit > 0 && src.len() <= BUDGET).then_some(src);
        self.trim(BUDGET);
    }
    fn trim(&mut self, budget: usize) {
        if self.limit == 0 {
            self.clear();
            return;
        }
        self.photos.truncate(self.limit);
        let mut bytes = 0;
        self.photos.retain(|p| {
            if p.len() > budget - bytes {
                return false;
            }
            bytes += p.len();
            true
        });
        if self.closed.as_ref().is_some_and(|old| {
            old.len() > budget - bytes && !self.photos.iter().any(|p| Arc::ptr_eq(p, old))
        }) {
            self.closed = None;
        }
    }
}

#[test]
fn bounded_history() {
    let mut h = History::new(5);
    let a = Arc::new(image::RgbaImage::new(8, 8));
    let b = Arc::new(image::RgbaImage::new(7, 8));
    h.remember(a.clone());
    h.remember(b.clone());
    h.remember(a.clone());
    assert_eq!(h.photos.len(), 2);
    h.recoverable(a.clone());
    h.trim(256);
    assert!(h.closed.is_some());
    assert_eq!(h.photos.len(), 1);
    h.recoverable(b);
    h.trim(256);
    assert!(h.closed.is_none());
    h.resize(0);
    h.remember(a.clone());
    h.recoverable(a);
    assert!(h.photos.is_empty() && h.closed.is_none());
}
