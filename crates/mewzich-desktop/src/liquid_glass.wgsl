fn rounded_surface_distance(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(point) - (half_size - vec2<f32>(radius));
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn backdrop_effect(input: BackdropInput, params: BackdropParams) -> vec4<f32> {
    let material = params.slots[0];
    let radius = clamp(material.x, 0.0, min(input.size.x, input.size.y) * 0.5);
    let half_size = input.size * 0.5;
    let point = (input.uv - vec2<f32>(0.5)) * input.size;
    let distance = rounded_surface_distance(point, half_size, radius);

    let gradient = vec2<f32>(
        rounded_surface_distance(point + vec2<f32>(1.0, 0.0), half_size, radius)
            - rounded_surface_distance(point - vec2<f32>(1.0, 0.0), half_size, radius),
        rounded_surface_distance(point + vec2<f32>(0.0, 1.0), half_size, radius)
            - rounded_surface_distance(point - vec2<f32>(0.0, 1.0), half_size, radius),
    );
    let normal = gradient / max(length(gradient), 0.0001);
    let depth = max(-distance, 0.0);
    let rim = 1.0 - smoothstep(0.0, max(material.z, 1.0), depth);
    let offset = -normal * material.y * rim;

    let diffused = sample_blurred_backdrop(input, offset);
    let sharp = sample_raw_backdrop(input, offset);
    let clarity = smoothstep(0.35, 1.0, rim) * 0.28;
    var color = mix(diffused, sharp, clarity);

    // A restrained neutral wash keeps foreground text readable without
    // replacing the live scene captured underneath the glass.
    color.rgb = mix(color.rgb, vec3<f32>(0.98, 0.99, 1.0), 0.045);
    let light = max(dot(normal, normalize(vec2<f32>(-0.72, -0.69))), 0.0);
    let highlight = pow(light, 3.0) * rim * 0.16;
    color.rgb = min(color.rgb + vec3<f32>(highlight), vec3<f32>(1.0));

    let coverage = 1.0 - smoothstep(-0.5, 0.5, distance);
    return vec4<f32>(color.rgb, coverage);
}
