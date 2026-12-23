use kernel_abi::Errno;

/// Convenience alias for a [`core::result::Result`] with [`GfxError`].
pub type Result<T> = core::result::Result<T, GfxError>;

/// Error type for graphics operations.
#[derive(Debug, PartialEq, Eq)]
pub enum GfxError {
    /// A shader was passed to the wrong pipeline slot (e.g. a fragment shader
    /// where a vertex shader was expected).
    WrongShaderKind,
    /// A pipeline's `vertex_stride` is zero or not a whole number of
    /// attributes.
    InvalidVertexStride,
    /// A vertex shader's `output_count` leaves no room for the position.
    InvalidOutputCount,
    /// `draw` was recorded before `bind_pipeline`.
    PipelineNotBound,
    /// `draw` was recorded before `bind_vertex_buffer`.
    VertexBufferNotBound,
    /// The recording calls `draw_indexed` before `bind_index_buffer`.
    IndexBufferNotBound,
    /// A vertex attribute range exceeds `vertex_stride`.
    InvalidVertexAttribute,
    /// A shader text does not start with `VERT` or `FRAG`.
    InvalidShaderSource,
    /// The backend cannot draw with a requested pipeline state, for example
    /// a blend mode or an attribute format of the software backend.
    UnsupportedState,
    /// `/dev/gpu0` is missing or has no 3D support.
    DeviceUnavailable,
    /// A syscall on `/dev/gpu0` failed.
    Device(Errno),
}
