fn rounded_surface_distance(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(point) - (half_size - vec2<f32>(radius));
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

fn backdrop_effect(input: BackdropInput, params: BackdropParams) -> vec4<f32> {
    let geometry = params.slots[0];
    let tint = params.slots[1];
    let accent = params.slots[2];
    let half_size = input.size * 0.5;
    let radius = clamp(geometry.x, 0.0, min(half_size.x, half_size.y));
    let point = (input.uv - vec2<f32>(0.5)) * input.size;
    let distance = rounded_surface_distance(point, half_size, radius);

    // The signed-distance gradient is the outward normal of the rounded glass pane.
    let normal_gradient = vec2<f32>(
        rounded_surface_distance(point + vec2<f32>(0.75, 0.0), half_size, radius)
            - rounded_surface_distance(point - vec2<f32>(0.75, 0.0), half_size, radius),
        rounded_surface_distance(point + vec2<f32>(0.0, 0.75), half_size, radius)
            - rounded_surface_distance(point - vec2<f32>(0.0, 0.75), half_size, radius),
    );
    let normal = normal_gradient / max(length(normal_gradient), 0.0001);
    let depth = max(-distance, 0.0);

    // A convex lens profile keeps the centre calm and bends scene details around the bezel.
    let bevel_width = max(geometry.z, 1.0);
    let bevel = clamp(1.0 - depth / bevel_width, 0.0, 1.0);
    let bevel_squared = bevel * bevel;
    let lens_slope = clamp(
        bevel * bevel_squared / sqrt(max(1.0 - bevel_squared * 0.90, 0.10)) * 0.62,
        0.0,
        1.55,
    );
    let displacement = -normal * lens_slope * max(geometry.y, 0.0);

    // The broad interior stays frosted; only the curved lip regains sharp scene detail.
    let edge_clarity = clamp(pow(bevel, 1.35) * 0.84, 0.0, 0.86);
    let blurred = backdrop_to_srgb(sample_blurred_backdrop(input, displacement).rgb);
    let sharp = backdrop_to_srgb(sample_raw_backdrop(input, displacement).rgb);
    var color = mix(blurred, sharp, edge_clarity);

    // Slight RGB separation follows the lens normal and is confined to the bevel.
    // Keep both samples unconditional so implicit texture derivatives remain uniform.
    let dispersion_offset = normal * (lens_slope * 1.7);
    let dispersed_red = backdrop_to_srgb(
        sample_raw_backdrop(input, displacement + dispersion_offset).rgb,
    ).r;
    let dispersed_blue = backdrop_to_srgb(
        sample_raw_backdrop(input, displacement - dispersion_offset).rgb,
    ).b;
    let dispersion = clamp(pow(bevel, 1.55) * 0.32, 0.0, 0.38);
    color.r = mix(color.r, dispersed_red, dispersion);
    color.b = mix(color.b, dispersed_blue, dispersion);

    // Preserve backdrop colour while adding a restrained, palette-aware glass film.
    let luminance = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = mix(vec3<f32>(luminance), color, 1.08);
    color = mix(color, tint.rgb, clamp(tint.a, 0.0, 0.45));

    // Opposing Fresnel catches define a narrow polished rim without veiling text.
    let key_light = normalize(vec2<f32>(-0.62, -0.78));
    let key = pow(max(dot(normal, key_light), 0.0), 2.2);
    let bounce = pow(max(dot(normal, -key_light), 0.0), 2.6) * 0.62;
    let specular_rim = 1.0 - smoothstep(0.0, 2.8, depth);
    let specular = clamp(specular_rim * (key + bounce) * 0.22, 0.0, 0.24);
    color = mix(color, vec3<f32>(0.98, 0.99, 1.0), specular);

    // A very soft accent glint and inner dark bevel give the edge depth, not a flat outline.
    let accent_arc = pow(max(dot(normal, key_light), 0.0), 3.0)
        + pow(max(dot(normal, -key_light), 0.0), 3.2) * 0.45;
    let accent_halo = exp(-pow((depth - 4.0) / 3.4, 2.0));
    color = mix(color, accent.rgb, clamp(accent_halo * accent_arc * accent.a, 0.0, 0.12));
    let inner_bevel = exp(-pow((depth - 6.0) / 5.0, 2.0)) * clamp(geometry.w, 0.0, 1.0);
    color *= 1.0 - inner_bevel * 0.09;

    let coverage = 1.0 - smoothstep(-0.5, 0.5, distance);
    return vec4<f32>(backdrop_from_srgb(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0))), coverage);
}
