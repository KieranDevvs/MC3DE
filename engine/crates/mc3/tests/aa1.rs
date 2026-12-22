use wgpu::*;
#[test]
fn aa1_corner_coverage_on_gpu() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    // Compile the actual shader functions in isolation, without a window or game assets.
    let code = src
        [src.find("fn edge_cross(").unwrap()..src.find("@vertex\nfn vs_aa1_edge").unwrap()]
        .to_string()
        + &src[src.find("fn aa1_sample(").unwrap()..src.find("fn aa1_coverage(").unwrap()]
        + r#"
 fn tri(a:vec2f,b:vec2f,c:vec2f,p:vec2f)->f32 { return aa1_sample(a,b,c,c,p); }
 @group(0) @binding(0) var<storage,read_write> data: array<f32>;
 @compute @workgroup_size(1) fn main() {
 let a=vec2f(0.25,0.25); let b=vec2f(4.25,0.25); let c=vec2f(0.25,4.25);
 data[0]=tri(a,b,c,vec2f(0,0));
 data[1]=tri(a,b,c,vec2f(1,0));
 data[2]=tri(c,b,a,vec2f(1,0));
 data[3]=tri(a,b,c,vec2f(1,1));
 data[4]=tri(a,b,c,vec2f(2,3));
 data[5]=tri(vec2f(0),vec2f(4,0),vec2f(0,4),vec2f(2,2));
 data[6]=tri(vec2f(0),vec2f(4,0),vec2f(0,4),vec2f(2,0));
 data[7]=tri(a,a,c,vec2f(0,1));
 let left=vec4f(-1,-1,1,2); let right=vec4f(1,-1,1,2); let back=vec4f(0,2,-2,-1);
 let scale=vec2f(6);
 let quad=edge_polygon(array(left,right,back),scale);
 data[8]=f32(quad.count);
 data[9]=quad.point[2].x;
 data[10]=aa1_sample(quad.point[0],quad.point[1],quad.point[2],quad.point[3],vec2f(4,-1));
 data[11]=f32(edge_polygon(array(left,back,vec4f(2,0,-2,-1)),scale).count);
 data[12]=f32(edge_polygon(array(back,back,back),scale).count);
 data[13]=f32(edge_polygon(array(left,right,vec4f(0,1,0,1)),scale).count);
 data[14]=f32(edge_polygon(array(left,right,vec4f(0,1,-1,0)),scale).count);
 data[15]=aa1_sample(quad.point[0],quad.point[1],quad.point[2],quad.point[3],vec2f(0,-1));
 }"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let values: Vec<_> = bytes[..32]
        .chunks_exact(4)
        .map(|x| (f32::from_le_bytes(x.try_into().unwrap()) * 128.) as u8)
        .collect();
    // Outside both edges, horizontal 3/4 (both windings), interior, diagonal 1/2,
    // bottom-right tie, top-left tie and zero area. GS scales by 65535 then shifts 9.
    assert_eq!(values, [0, 95, 95, 0, 63, 127, 0, 0]);
    let clipped: Vec<_> = bytes[32..]
        .chunks_exact(4)
        .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
        .collect();
    // A single hidden vertex produces a quad with no internal AA seam. Two
    // hidden vertices leave a triangle. A vertex on the near plane occurs once.
    assert_eq!(clipped[0], 4.0);
    assert!((clipped[1] - 4.0).abs() < 1e-5);
    assert_eq!(clipped[2], 85.0 / 128.0);
    assert_eq!(clipped[3..], [3.0, 0.0, 3.0, 4.0, 0.0]);
}

#[test]
fn sharp_miters_keep_both_edges_one_pixel_out() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let code = src[src.find("fn edge_miter(").unwrap()..src.find("@vertex\nfn vs_aa1_edge").unwrap()]
        .to_string()
        + r#"
@group(0) @binding(0) var<storage,read_write> data: array<f32>;
@compute @workgroup_size(1) fn main() {
    let a = vec2f(0,1);
    let b = normalize(vec2f(1,-64));
    let o = edge_miter(a,b);
    let r = edge_miter(b,a);
    data[0] = dot(o,a);
    data[1] = dot(o,b);
    data[2] = dot(r,a);
    data[3] = dot(r,b);
    data[4] = edge_miter(a,a).y;
    data[5] = edge_miter(a,vec2f(1,0)).x;
    data[6] = length(edge_miter(a,-a));
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    for (i, x) in bytes[..28].chunks_exact(4).enumerate() {
        let expected = if i == 6 { 0.0 } else { -1.0 };
        assert!((f32::from_le_bytes(x.try_into().unwrap()) - expected).abs() < 1e-5);
    }
}

/// GU-167 / GU-184: `garage_lightmap_subtract`'s second pass, (Cd - Cs) * As >> 7 in whole bytes with the frame clamp,
/// and the alpha pass 1 left.
#[test]
fn garage_lightmap_subtracts_and_keeps_pass_one_alpha() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let start = src.find("fn garage_lightmap(").unwrap();
    let end = start + src[start..].find("\n}\n").unwrap() + 3;
    let code = src[start..end].to_string()
        + r#"
@group(0) @binding(0) var<storage,read_write> data: array<vec4f>;
@compute @workgroup_size(1) fn main() {
    let base = vec4f(vec3f(191, 128, 32) / 255.0, 0.25);
    data[0] = garage_lightmap(base, vec4f(vec3f(64) / 255.0, 0.5), 0.0);
    data[1] = garage_lightmap(base, vec4f(0,0,0,1), 1.0);
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let v: Vec<_> = bytes[..32].chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
    let b: Vec<_> = v.iter().map(|x| (x * 255.0 + 0.5).floor()).collect();
    // (191 - 64) * 64 >> 7 = 63 (63.5 floored), (128 - 64) >> 1 = 32, 32 - 64 clamped.
    assert_eq!([b[0], b[1], b[2], v[3]], [63.0, 32.0, 0.0, 0.0]);
    assert_eq!([b[4], b[5], b[6], v[7]], [191.0, 128.0, 32.0, 0.25]);
}

/// GU-182: the parked car's modes (`garage_car`): the lit base with its alpha, the chrome's doubled reflection, the
/// glass's own texel and the opaque rubber.
#[test]
fn garage_car_modes() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let part = |name: &str| {
        let start = src.find(name).unwrap();
        src[start..start + src[start..].find("\n}\n").unwrap() + 3].to_string()
    };
    let code = part("fn gs_modulate(") + &part("fn garage_car(") + r#"
@group(0) @binding(0) var<storage,read_write> data: array<vec4f>;
@compute @workgroup_size(1) fn main() {
    let t = vec4f(vec3f(200) / 255.0, 0.5);
    let r = vec4f(vec3f(100) / 255.0, 0.25);
    let v = vec4f(vec3f(0.5), 0.5);
    data[0] = garage_car(0u, t, r, v, 0.5);
    data[1] = garage_car(1u, t, r, v, 0.5);
    data[2] = garage_car(2u, t, r, v, 0.5);
    data[3] = garage_car(3u, t, r, v, 1.0);
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let v: Vec<_> = bytes[..64].chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
    let got: Vec<_> = v.chunks_exact(4).map(|c| ((c[0] * 255.0 + 0.5).floor(), c[3])).collect();
    // 200 * 32 >> 7 = 50; 100 * 127 >> 7 = 99; the texel; 200 * 64 >> 7 = 100.
    assert_eq!(got, [(50.0, 0.25), (99.0, 1.0), (100.0, 0.25), (100.0, 1.0)]);
}

/// GU-162: the Disruptor's additive layers with COLCLAMP 0 keep the sum's low byte.
#[test]
fn unclamped_additive_wraps() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let start = src.find("fn wrap_add(").unwrap();
    let code = src[start..start + src[start..].find("\n}\n").unwrap() + 3].to_string()
        + r#"
@group(0) @binding(0) var<storage,read_write> data: array<vec4f>;
@compute @workgroup_size(1) fn main() {
    // 200 + (100 * 0x80 >> 7) = 300 -> 44; 155 + 100 = 255 stays; 156 + 100 = 256 -> 0.
    data[0] = vec4f(wrap_add(vec3f(200, 155, 156) / 255.0, vec4f(vec3f(100) / 255.0, 1)) * 255.0, 0);
    // 10 + (101 * 0x40 >> 7) = 60.
    data[1] = vec4f(wrap_add(vec3f(10) / 255.0, vec4f(vec3f(101) / 255.0, 0.5)) * 255.0, 0);
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let v: Vec<_> = bytes[..32].chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap()).round()).collect();
    assert_eq!(v, [44.0, 255.0, 0.0, 0.0, 60.0, 60.0, 60.0, 0.0]);
}

/// GU-184: the GS's MODULATE, (T * C) >> 7 of whole bytes clamped at 255.
#[test]
fn modulate_drops_the_fractions_as_the_gs() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let start = src.find("fn gs_modulate(").unwrap();
    let end = start + src[start..].find("\n}\n").unwrap() + 3;
    let code = src[start..end].to_string()
        + r#"
@group(0) @binding(0) var<storage,read_write> data: array<vec4f>;
@compute @workgroup_size(1) fn main() {
    // Every whole byte under 0x80 keeps itself: data[0].x counts the ones that do not.
    var bad = 0.0;
    for (var i = 0; i < 256; i++) {
        if (abs(gs_modulate(vec3f(f32(i) / 255.0), vec3f(1)).x * 255.0 - f32(i)) > 0.01) { bad += 1.0; }
    }
    data[0] = vec4f(bad, 0, 0, 0);
    // A bilinear 100.9 is 100; a colour of 63.9 is 63; 200 * 0xFF >> 7 clamps.
    data[1] = vec4f(gs_modulate(vec3f(100.9, 101, 200) / 255.0, vec3f(1, 63.9 / 128.0, 255.0 / 128.0)) * 255.0, 0);
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let v: Vec<_> = bytes[..32].chunks_exact(4).map(|x| f32::from_le_bytes(x.try_into().unwrap())).collect();
    assert_eq!(v[0], 0.0);
    // 101 * 63 >> 7 = 49.
    assert_eq!([v[4].round(), v[5].round(), v[6].round()], [100.0, 49.0, 255.0]);
}

#[test]
fn frame_alpha_preserves_gs_byte_boundaries() {
    let src = include_str!("../../mc3-render/src/scene.wgsl").replace("\r\n", "\n");
    let code = src[src.find("fn rider_alpha(").unwrap()..src.find("fn rider_fold(").unwrap()]
        .to_string()
        + &src[src.find("fn water_alpha(").unwrap()..src.find("fn water(in:").unwrap()]
        + r#"
@group(0) @binding(0) var<storage,read_write> data: array<f32>;
@compute @workgroup_size(1) fn main() {
    data[0] = water_alpha(0., 1., 64.);
    data[1] = water_alpha(1./128., 1., 64.);
    data[2] = water_alpha(2./128., 1., 64.);
    data[3] = water_alpha(1., 1., 100.);
    data[4] = rider_alpha(1., 0.);
    data[5] = rider_alpha(1., 1.);
    data[6] = rider_alpha(0.5, 63.75/128.);
    data[7] = rider_alpha(63./128., 0.5);
}"#;
    let Some(bytes) = compute_samples(code) else {
        return;
    };
    let values: Vec<_> = bytes[..32]
        .chunks_exact(4)
        .map(|x| f32::from_le_bytes(x.try_into().unwrap()) * 128.0)
        .collect();
    assert_eq!(values, [0., 0., 1., 100., 0., 128., 31., 31.]);
}

fn compute_samples(code: String) -> Option<Vec<u8>> {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("Shader GPU check skipped: no adapter");
        return None;
    };
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let module = d.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(code.into()),
    });
    let pipe = d.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let buf = |usage| {
        d.create_buffer(&BufferDescriptor {
            label: None,
            usage,
            size: 64,
            mapped_at_creation: false,
        })
    };
    let out = buf(BufferUsages::COPY_SRC | BufferUsages::STORAGE);
    let target = buf(BufferUsages::COPY_DST | BufferUsages::MAP_READ);
    let bg = d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: 0,
            resource: out.as_entire_binding(),
        }],
    });
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &target, 0, 64);
    q.submit([enc.finish()]);
    let slice = target.slice(..);
    slice.map_async(MapMode::Read, |r| r.unwrap());
    d.poll(PollType::wait_indefinitely()).unwrap();
    let bytes = slice.get_mapped_range().unwrap();
    Some(bytes.to_vec())
}
