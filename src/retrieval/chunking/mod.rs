//! Splitting a Markdown body into chunks.

pub mod chunk_model;
mod chunk_splitter;
mod markdown_outline;
mod section_merger;

pub use chunk_splitter::split_markdown;
