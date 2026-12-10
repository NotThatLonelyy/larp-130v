//! A mesh pipeline is never left bound behind its own draws on an Intel
//! card. The Arc B580 hung (`DXGI_ERROR_DEVICE_HUNG`, page fault in the
//! driver's `0x8000...` address range) whenever a mesh pipeline stayed bound
//! on a list while copies, clears, dispatches, barriers, another mesh
//! pipeline, or list close were recorded after it.
//!
//! So a list that has a mesh pipeline bound gets a plain vertex pipeline (the
//! rest pipeline) before other work is recorded into it (`HostList::leave_mesh`).
//! A run of identical mesh dispatches with nothing recorded between them keeps
//! its one bind.
//!
//! `LARP_MESH_REST`: `off`/`0` (never), `bind`/`1`/`on` (bind the rest
//! pipeline), `draw`/`2` (bind it and draw one clipped point, for drivers that
//! only take in a pipeline at a draw), `scoped`/`3` (B390 build: as `bind`,
//! but a vertex graphics pipeline bound next takes the mesh pipeline's place
//! with no rest pipeline between them, and the rest pipeline is made on the
//! mesh pipeline's own root signature, so the root signature and its
//! arguments stay bound and are not sent again). Default: `bind` on an Intel
//! card (`0x8086`), `off` on others.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_POINTLIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::s;

/// Since the last frame line: mesh pipelines bound on host lists, rest
/// pipelines bound, rest draws, rests on the mesh pipeline's root signature,
/// and mesh pipelines a vertex pipeline replaced ([`line`]).
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// A mesh pipeline was bound on a host list.
pub(crate) fn note_mesh_bind() {
    COUNTS[0].fetch_add(1, Ordering::Relaxed);
}

/// A vertex graphics pipeline took a mesh pipeline's place ([`Mode::Scoped`]).
pub(crate) fn note_replaced() {
    COUNTS[4].fetch_add(1, Ordering::Relaxed);
}

/// Logs per-frame mesh and rest bind counts alongside the frame-rate line.
pub(crate) fn line(frames: f64) {
    let [mesh, rests, draws, kept, replaced] = [0, 1, 2, 3, 4].map(|i| COUNTS[i].swap(0, Ordering::Relaxed) as f64 / frames);
    if mode() != Mode::Off && mesh + rests > 0.0 {
        tracing::info!(
            "mesh pipelines per frame (LARP_MESH_REST={:?}): {mesh:.1} bound, {rests:.1} rest pipelines bound ({draws:.1} with a draw, {kept:.1} on the mesh root signature), {replaced:.1} replaced by a vertex pipeline",
            mode()
        );
    }
}

/// What [`record`] does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Off,
    Bind,
    Draw,
    Scoped,
}

/// [`Mode`], from `LARP_MESH_REST` or the host GPU vendor.
pub(crate) fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = match std::env::var("LARP_MESH_REST").ok().as_deref().map(str::trim) {
            Some("off" | "0") => Mode::Off,
            Some("bind" | "1" | "on") => Mode::Bind,
            Some("draw" | "2") => Mode::Draw,
            Some("scoped" | "3") => Mode::Scoped,
            _ if crate::host::is_intel() => Mode::Bind,
            _ => Mode::Off,
        };
        if mode != Mode::Off {
            tracing::info!(?mode, "mesh pipelines are unbound before other work (LARP_MESH_REST)");
        }
        mode
    })
}

/// [`Mode::Scoped`].
pub(crate) fn scoped() -> bool {
    mode() == Mode::Scoped
}

/// The vertex shader of [`SOURCE`] without a root signature of its own, for
/// rest pipelines made on the title's root signatures.
const SOURCE_PLAIN: &str = r#"
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(2, 2, 2, 1); }
"#;

/// Rest pipelines by graphics root signature (raw), each holding the root
/// signature so its address is not another's; `None` where one could not be
/// made.
type Kept = HashMap<usize, Option<(ID3D12RootSignature, ID3D12PipelineState)>>;

/// [`Mode::Scoped`]: records the rest pipeline made on graphics root signature
/// `root` (raw; the list keeps it, and it is bound), which leaves the root
/// signature and its arguments as they are. False if there is none (the
/// caller records the plain one, [`record`]).
pub(crate) fn record_kept(list: &ID3D12GraphicsCommandList, root: usize) -> bool {
    use windows::core::Interface;
    static KEPT: OnceLock<RwLock<Kept>> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    let found = kept.read().unwrap_or_else(|e| e.into_inner()).get(&root).map(|k| k.as_ref().map(|(_, pso)| pso.clone()));
    let pso = match found {
        Some(pso) => pso,
        None => {
            let mut map = kept.write().unwrap_or_else(|e| e.into_inner());
            map.entry(root)
                .or_insert_with(|| {
                    let raw = root as *mut core::ffi::c_void;
                    // SAFETY: a live root signature the list keeps (`HostList::mesh_bound`).
                    let sig = unsafe { ID3D12RootSignature::from_raw_borrowed(&raw) }.cloned()?;
                    match make_kept(&sig) {
                        Ok(pso) => Some((sig, pso)),
                        Err(e) => {
                            tracing::warn!(error = %e, "no rest pipeline on a mesh root signature: the plain one is used for it");
                            None
                        }
                    }
                })
                .as_ref()
                .map(|(_, pso)| pso.clone())
        }
    };
    let Some(pso) = pso else { return false };
    // SAFETY: an open list and a live pipeline on the bound root signature.
    unsafe { list.SetPipelineState(&pso) };
    COUNTS[1].fetch_add(1, Ordering::Relaxed);
    COUNTS[3].fetch_add(1, Ordering::Relaxed);
    true
}

fn make_kept(root: &ID3D12RootSignature) -> windows::core::Result<ID3D12PipelineState> {
    static VS: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    let device = &crate::host::host().ok_or_else(windows::core::Error::empty)?.device;
    let vs = VS
        .get_or_init(|| {
            let mut code: Option<ID3DBlob> = None;
            // SAFETY: the source and names live through the call; the blob's
            // bytes are copied while it lives.
            unsafe {
                D3DCompile(
                    SOURCE_PLAIN.as_ptr().cast(),
                    SOURCE_PLAIN.len(),
                    s!("mesh_rest_plain"),
                    None,
                    None,
                    s!("vs"),
                    s!("vs_5_1"),
                    0,
                    0,
                    &mut code,
                    None,
                )
                .ok()?;
                let blob = code?;
                Some(std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()).to_vec())
            }
        })
        .as_ref()
        .ok_or_else(windows::core::Error::empty)?;
    // SAFETY: the root signature and bytecode live through the call.
    unsafe {
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(root),
            VS: D3D12_SHADER_BYTECODE { pShaderBytecode: vs.as_ptr().cast(), BytecodeLength: vs.len() },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT,
            NumRenderTargets: 0,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        device.CreateGraphicsPipelineState(&desc)
    }
}

/// A vertex shader alone, with an empty root signature; its one point is
/// outside the clip volume.
const SOURCE: &str = r#"
[RootSignature("")]
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(2, 2, 2, 1); }
"#;

/// The rest pipeline and its root signature.
pub(crate) struct Rest {
    pub(crate) root: ID3D12RootSignature,
    pub(crate) pso: ID3D12PipelineState,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Rest {}
// SAFETY: as above.
unsafe impl Sync for Rest {}

/// The rest pipeline, made on first use; `None` if it cannot be made.
pub(crate) fn rest() -> Option<&'static Rest> {
    static REST: OnceLock<Option<Rest>> = OnceLock::new();
    REST.get_or_init(|| {
        let made = crate::host::host().ok_or_else(windows::core::Error::empty).and_then(|h| make(&h.device));
        match made {
            Ok(rest) => Some(rest),
            Err(e) => {
                tracing::warn!(error = %e, "no rest pipeline: mesh pipelines stay bound");
                None
            }
        }
    })
    .as_ref()
}

fn make(device: &ID3D12Device) -> windows::core::Result<Rest> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the calls; the blob's bytes
    // live while it does.
    unsafe {
        D3DCompile(
            SOURCE.as_ptr().cast(),
            SOURCE.len(),
            s!("mesh_rest"),
            None,
            None,
            s!("vs"),
            s!("vs_5_1"),
            0,
            0,
            &mut code,
            None,
        )?;
        let vs = code.ok_or_else(windows::core::Error::empty)?;
        let bytes = std::slice::from_raw_parts(vs.GetBufferPointer().cast::<u8>(), vs.GetBufferSize());
        let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: vs.GetBufferPointer(),
                BytecodeLength: vs.GetBufferSize(),
            },
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_NONE,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT,
            NumRenderTargets: 0,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let pso = device.CreateGraphicsPipelineState(&desc)?;
        Ok(Rest { root, pso })
    }
}

/// Records the rest pipeline into `list` (and with [`Mode::Draw`] its clipped
/// point). The list's graphics root signature and pipeline change, and with a
/// draw its topology: the caller sets them again. False if nothing was
/// recorded.
pub(crate) fn record(list: &ID3D12GraphicsCommandList) -> bool {
    let mode = mode();
    if mode == Mode::Off {
        return false;
    }
    let Some(rest) = rest() else { return false };
    // SAFETY: an open list and live objects.
    unsafe {
        list.SetGraphicsRootSignature(&rest.root);
        list.SetPipelineState(&rest.pso);
        if mode == Mode::Draw {
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_POINTLIST);
            list.DrawInstanced(1, 1, 0, 0);
        }
    }
    COUNTS[1].fetch_add(1, Ordering::Relaxed);
    if mode == Mode::Draw {
        COUNTS[2].fetch_add(1, Ordering::Relaxed);
    }
    true
}

/// `LARP_MESH_FENCE=1`: emit an empty UAV barrier after every rest transition
/// and leave the mesh pipeline after every mesh dispatch/indirect.
pub(crate) fn fenced() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = mode() != Mode::Off && std::env::var("LARP_MESH_FENCE").as_deref() == Ok("1");
        if on {
            tracing::warn!("LARP_MESH_FENCE: a UAV barrier follows every mesh draw");
        }
        on
    })
}

/// `LARP_MESH_REST_DIRECT=1`: leave the mesh pipeline immediately after every
/// mesh dispatch/indirect (not just on pipeline/work transitions).
pub(crate) fn rest_direct() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = mode() != Mode::Off && std::env::var("LARP_MESH_REST_DIRECT").as_deref() == Ok("1");
        if on {
            tracing::info!("LARP_MESH_REST_DIRECT: the rest pipeline follows every mesh draw");
        }
        on
    })
}

/// The barrier of [`fenced`], recorded after the rest pipeline.
pub(crate) fn fence(list: &ID3D12GraphicsCommandList) {
    if !fenced() {
        return;
    }
    let barrier = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
    // SAFETY: an open list; a UAV barrier naming no resource.
    unsafe { list.ResourceBarrier(&[barrier]) };
}
