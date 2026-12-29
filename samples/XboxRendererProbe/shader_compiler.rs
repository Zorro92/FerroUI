//! The shader compilers a renderer may find at run time.

use crate::com::{create, entry_point, library, method, Raw};
use crate::results::{hex, nested, Failure, Result};
use crate::stage::Stage;
use ferroui_microcom::{ComPtr, IUnknown, Interface};
use serde_json::{json, Value};
use std::ffi::{c_char, CStr};

const GRAPHICS: &CStr = c"
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(id & 1, id >> 1, 0, 1); }
float4 ps(float4 position : SV_Position) : SV_Target { return float4(position.xy, 0, 1); }
RWStructuredBuffer<uint> values : register(u0);
[numthreads(4, 1, 1)] void cs(uint3 id : SV_DispatchThreadID) { values[id.x] = id.x * 2; }
";

const TARGETS: [(&CStr, &CStr); 8] = [
    (c"vs", c"vs_4_0"),
    (c"ps", c"ps_4_0"),
    (c"cs", c"cs_4_1"),
    (c"vs", c"vs_5_0"),
    (c"ps", c"ps_5_0"),
    (c"cs", c"cs_5_0"),
    (c"vs", c"vs_5_1"),
    (c"ps", c"ps_5_1"),
];

type Compile = unsafe extern "system" fn(
    *const c_char,
    usize,
    *const c_char,
    Raw,
    Raw,
    *const c_char,
    *const c_char,
    u32,
    u32,
    *mut Raw,
    *mut Raw,
) -> i32;

pub fn check(stage: &Stage, values: &mut Value) -> Result {
    values["dxcompiler_dll"] = present("dxcompiler.dll");
    values["dxil_dll"] = present("dxil.dll");
    stage.step("LoadLibraryExW(d3dcompiler_47.dll)");
    // SAFETY: the signature of D3DCompile.
    let compile: Compile = unsafe { entry_point("d3dcompiler_47.dll", c"D3DCompile")? };
    let mut failed = Vec::new();
    for (entry, target) in TARGETS {
        let name = target.to_string_lossy();
        stage.step(&format!("D3DCompile({name})"));
        let result = compile_one(compile, entry, target);
        if result.is_err() {
            failed.push(name.clone().into_owned());
        }
        values["d3dcompiler_47"][&*name] =
            nested(result.map(|size| json!({"bytecode_bytes": size})));
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(Failure::new(format!("D3DCompile: {}", failed.join(", "))))
    }
}

/// Whether the system has the library. The probe does not ship it.
fn present(name: &str) -> Value {
    match library(name) {
        Ok(_) => json!({"present": true}),
        Err(error) => json!({"present": false, "hresult": error.hresult.map(hex)}),
    }
}

/// The size of the bytecode.
fn compile_one(compile: Compile, entry: &CStr, target: &CStr) -> Result<usize> {
    let mut messages = std::ptr::null_mut();
    let source = GRAPHICS.to_bytes();
    let (name, macros, include) = (std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the source is passed with its length, the names are terminated, and the results are
    // counted references to ID3DBlob or null.
    let code = unsafe {
        create::<IUnknown>("D3DCompile", |out| {
            let text = source.as_ptr().cast();
            let (entry, target) = (entry.as_ptr(), target.as_ptr());
            compile(
                text,
                source.len(),
                name,
                macros,
                include,
                entry,
                target,
                0,
                0,
                out,
                &mut messages,
            )
        })
    };
    // SAFETY: as above.
    let messages = unsafe { ComPtr::<IUnknown>::from_raw(messages.cast()) };
    match code {
        Ok(code) => Ok(blob(&code).len()),
        Err(error) => {
            let text = messages
                .map(|blob_object| String::from_utf8_lossy(blob(&blob_object)).into_owned());
            Err(Failure {
                detail: format!("D3DCompile: {}", text.unwrap_or_default().trim()),
                ..error
            })
        }
    }
}

/// The content of an ID3DBlob.
fn blob(object: &ComPtr<IUnknown>) -> &[u8] {
    let this = object.as_raw().cast();
    // SAFETY: slots 3 (GetBufferPointer) and 4 (GetBufferSize) of ID3DBlob, whose content does not
    // change and lives as long as the object.
    unsafe {
        let data = method!(object, 3, unsafe extern "system" fn(Raw) -> *const u8)(this);
        let size = method!(object, 4, unsafe extern "system" fn(Raw) -> usize)(this);
        std::slice::from_raw_parts(data, size)
    }
}
