struct SceneUniforms {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    sun_dir_int: vec4<f32>,  // xyz=sun_dir, w=sun_intensity
    sky_gi: vec4<f32>,       // xyz=sky_color, w=gi_intensity
    ground_and_color_levels: vec4<f32>,   // xyz=ground_bounce, w=color_levels
    cam_pos_exp: vec4<f32>,  // xyz=camera_pos, w=exposure
    mode_snap: vec4<f32>,                 // x=view_mode, y=vertex_snap_grid, z=time, w=local_light_count
    point_pos_rad: array<vec4<f32>, 32>,   // xyz=pos, w=radius (Mandato 44 WS03: 32 simultaneous local/area lights)
    point_col_int: array<vec4<f32>, 32>,   // xyz=color, w=intensity
    point_dir_type: array<vec4<f32>, 32>,  // xyz=forward dir, w=type (0=Point, 1=Spot, 2=Rect, 3=Disk, 4=Sphere, 5=Tube)
    point_spot_rect: array<vec4<f32>, 32>, // x=cos(inner), y=cos(outer), z=rect_w, w=rect_h
    post_fx: vec4<f32>,                   // x=bloom, y=vignette, z=saturation, w=crt_scanlines
    gi_px: vec4<f32>,                   // xyz=+X bounce RGB, w=gi_quality (0=Low,1=Med,2=High,3=Ultra)
    gi_nx: vec4<f32>,                   // xyz=-X bounce RGB, w=fog_density
    gi_pz: vec4<f32>,                     // xyz=+Z bounce RGB, w=gi_bounce_strength
    gi_nz: vec4<f32>,                     // xyz=-Z bounce RGB, w=gi_ao_strength
    local_shadow_vp: array<mat4x4<f32>, 3>, // Atlas Tiles 1, 2, 3 shadow view-proj matrices
    local_shadow_idx: vec4<f32>,          // xyz=local light index for tile 1,2,3 (-1 if none), w=active count
    sun_color_sh: vec4<f32>,              // xyz=directional sun RGB color, w=1.0 if sun casts shadows + tm_id*10
    character_contact_ao: vec4<f32>,      // xyz=active player foot world position, w=contact shadow strength (0..1)
    grading_wb_contrast: vec4<f32>,       // xyz=white balance RGB, w=contrast
    grading_lift_vib: vec4<f32>,          // xyz=lift RGB, w=vibrance
    grading_gamma_ab: vec4<f32>,          // xyz=gamma RGB, w=ab_split_x_px (<0 disabled)
    grading_gain_flags: vec4<f32>,        // xyz=gain RGB, w=ablation bitmask
    rt_and_viewport: vec4<f32>,           // xy=viewport px, z=rt_refl_boost, w=rt_shadow_boost
    sky_environment: vec4<f32>,           // authored sRGB sky color, independent of probe irradiance
    ground_environment: vec4<f32>,        // authored sRGB ground color
    env_sh: array<vec4<f32>, 9>,          // Mandato 34 WS21: SH9 irradiance of the bound HDRI
    env_params: vec4<f32>,                // x=enabled, y=lighting intensity, z=rotation rad, w=max mip
    env_params2: vec4<f32>,               // x=background, y=specular, z=diffuse intensity, w=sun extracted
    inverse_vp: mat4x4<f32>,
    // Mandato 44 WS01/WS02: Scalable 32-Probe World-Space Multi-Bounce GI Volume + 16 Dynamic Slab AABB Occluders
    gi_probe_pos_rad: array<vec4<f32>, 32>, // xyz=world pos, w=influence radius (0=inactive)
    gi_probe_col_nrm: array<vec4<f32>, 32>, // xyz=linear HDR multi-bounce radiance, w=packed normal axis (0=omni, 1..6=+-XYZ)
    gi_occ_min: array<vec4<f32>, 16>,       // xyz=aabb min, w=1.0 if active
    gi_occ_max: array<vec4<f32>, 16>,       // xyz=aabb max, w=0.0
    sun_pages: array<vec4<u32>, 16>,
    // Mandato 58: DragonSky, DragonClouds, DragonWeather, Celestial & Artistic Style uniforms
    dragon_cloud_params: vec4<f32>,     // x=coverage, y=density, z=silver_lining_g, w=raymarch_steps
    dragon_weather_params: vec4<f32>,   // x=wetness, y=puddles, z=snow, w=lightning_flash
    dragon_celestial_params: vec4<f32>, // xyz=moon_dir, w=lunar_phase_01
    dragon_style_params: vec4<f32>,     // x=sky_sat, y=cloud_rim_boost, z=sunset_pink_purple, w=stylization_01
    dragon_wind_stars: vec4<f32>,       // x=wind_x, y=wind_z, z=sidereal_angle_rad, w=milky_way_intensity
};
