//! حساب ثقيل على كرت محدد (Direct3D 11)، وجوابه لازم يضل نفسه.
use super::Ctl;
use crate::{from_wide, text, Res};
use oncore_device::{exam::{steady, GpuRun}, facts::clean};
use std::time::{Duration, Instant};
use windows::core::{s, Interface};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{Fxc::D3DCompile, D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;

const GROUPS: u32 = 1024;
const THREADS: usize = GROUPS as usize * 64;
/// شغل الدورة الوحدة بكل خيط: 8 × 4 × 4 × (ضرب وجمع)
const FLOP_PER_ROUND: f64 = (THREADS * 8 * 4 * 4 * 2) as f64;
/// دفعات قصيرة: ويندوز بيقطع الكرت إذا علّق ثانيتين، والشاشة بتضل ترسم
const BATCH_SECS: f64 = 0.015;
const MAX_ROUNDS: u32 = 1 << 20;
const WARM_UP: Duration = Duration::from_secs(2);

struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    work: ID3D11Buffer,
    answer: ID3D11Buffer,
    copy: ID3D11Buffer,
}

fn adapter(name: &str) -> Res<IDXGIAdapter> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(text)?;
    (0..)
        .map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok())
        .find(|a| unsafe { a.GetDesc1() }.is_ok_and(|d| clean(&from_wide(&d.Description)).as_deref() == Some(name)))
        .ok_or_else(|| "adapter".to_string())?
        .cast()
        .map_err(text)
}

impl Card {
    fn open(name: &str) -> Res<Self> {
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                &adapter(name)?,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(text)?;
            let device: ID3D11Device = device.ok_or("device")?;
            let context: ID3D11DeviceContext = context.ok_or("context")?;
            let source = include_str!("gpu.hlsl");
            let mut code = None;
            D3DCompile(source.as_ptr().cast(), source.len(), None, None, None, s!("main"), s!("cs_5_0"), 0, 0, &mut code, None)
                .map_err(text)?;
            let code = code.ok_or("shader")?;
            let code = std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize());
            let mut shader = None;
            device.CreateComputeShader(code, None, Some(&mut shader)).map_err(text)?;
            let buffer = |d: D3D11_BUFFER_DESC| {
                let mut b = None;
                device.CreateBuffer(&d, None, Some(&mut b)).map_err(text)?;
                b.ok_or_else(|| "buffer".to_string())
            };
            let bytes = THREADS as u32 * 4;
            let work = buffer(D3D11_BUFFER_DESC {
                ByteWidth: 16,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            })?;
            let answer = buffer(D3D11_BUFFER_DESC {
                ByteWidth: bytes,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                StructureByteStride: 4,
                ..Default::default()
            })?;
            let copy = buffer(D3D11_BUFFER_DESC {
                ByteWidth: bytes,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            })?;
            let mut view = None;
            device.CreateUnorderedAccessView(&answer, None, Some(&mut view)).map_err(text)?;
            context.CSSetShader(shader.as_ref(), None);
            context.CSSetUnorderedAccessViews(0, 1, Some(&view), None);
            context.CSSetConstantBuffers(0, Some(&[Some(work.clone())]));
            Ok(Self { device, context, work, answer, copy })
        }
    }

    /// دفعة وحدة وجوابها. خطأ يعني التعريف وقع أو الكرت اختفى
    fn batch(&self, rounds: u32, out: &mut Vec<u32>) -> Res<()> {
        unsafe {
            let work = [rounds, 0, 0, 0];
            self.context.UpdateSubresource(&self.work, 0, None, work.as_ptr().cast(), 0, 0);
            self.context.Dispatch(GROUPS, 1, 1);
            self.context.CopyResource(&self.copy, &self.answer);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(text)?;
            out.clear();
            out.extend_from_slice(std::slice::from_raw_parts(map.pData.cast::<u32>(), THREADS));
            self.context.Unmap(&self.copy, 0);
            self.device.GetDeviceRemovedReason().map_err(text)
        }
    }
}

pub fn run(ctl: &Ctl, name: &str, on_battery: bool) -> Res<GpuRun> {
    let start = Instant::now();
    let card = Card::open(name)?;
    let mut run = GpuRun { on_battery, ..Default::default() };
    let (mut rounds, mut now, mut first) = (4u32, vec![], vec![]);
    // أول إشي كم شغل بتساع الدفعة. الكرت بيصحى على مهله، والدفعة اللي بتنختار وهو نايم بتتركه فاضي
    while !ctl.over() {
        let at = Instant::now();
        if card.batch(rounds, &mut now).is_err() {
            run.lost = true;
            return Ok(run);
        }
        let full = at.elapsed().as_secs_f64() >= BATCH_SECS || rounds >= MAX_ROUNDS;
        if full && start.elapsed() > WARM_UP {
            break;
        }
        rounds *= if full { 1 } else { 2 };
    }
    let (mut rates, mut done, mut since) = (vec![], 0u32, Instant::now());
    while !ctl.over() {
        if card.batch(rounds, &mut now).is_err() {
            run.lost = true;
            break;
        }
        if first.is_empty() {
            first.clone_from(&now);
        } else if first != now {
            run.errors += 1;
        }
        done += 1;
        let secs = since.elapsed().as_secs_f64();
        if secs >= 1.0 {
            rates.push(done as f64 * rounds as f64 * FLOP_PER_ROUND / secs / 1e9);
            (done, since) = (0, Instant::now());
        }
    }
    run.secs = start.elapsed().as_secs_f64();
    run.vs_peak = steady(&rates);
    run.gflops = rates.iter().copied().fold(0.0, f64::max);
    Ok(run)
}
