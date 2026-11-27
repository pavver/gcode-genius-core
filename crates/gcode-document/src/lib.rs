//! A G-code document for visualization: the text in chunks, each with its
//! tokens and its page of toolpath segments.
//!
//! [`load`] lexes chunks on worker threads and builds the pages in order on the
//! calling thread, handing pages out in batches so a renderer can draw a large
//! file while it is still being read. [`Document::edit`] re-lexes the chunks an
//! edit touches and reruns the following pages until the machine state is
//! unchanged.

mod document;
mod load;

use gcode_machine::Page;
use std::sync::Arc;

pub use document::{CHUNK_BYTES, Document, TextPosition};
pub use load::{LoadEvent, LoadOptions, Loader, Progress, load};

/// Stable id of a page while the document lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageId(pub u64);

pub type Pages = Vec<(PageId, Arc<Page>)>;

/// A change of the page list, applied in order.
#[derive(Debug, Clone)]
pub enum PageOp {
    /// Pages to put after `after` (at the start when `None`).
    Insert {
        after: Option<PageId>,
        pages: Pages,
    },
    /// New segments for an existing page.
    Replace {
        id: PageId,
        page: Arc<Page>,
    },
    Remove {
        ids: Vec<PageId>,
    },
}
