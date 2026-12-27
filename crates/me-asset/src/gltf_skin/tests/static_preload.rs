use super::*;

#[test]
fn static_preload_reads_only_valid_bounded_hits_for_the_current_source() {
    let mut fixture = Fixture::new();
    fixture.document["skins"] = json("[]");
    fixture.document["nodes"][0].as_object_mut().unwrap().remove("skin");
    let path = fixture.glb();
    let directory = fixture.directory.join("preload-cache");
    assert!(StaticModelCache::open(directory.clone()).is_none());
    let cache = CookCache::new(&directory, u64::MAX).unwrap();
    assert!(StaticModelCache::open(directory.clone()).is_none());
    let serial = cached_cook_gltf_model(&cache, &path, 0).unwrap();
    let preload = StaticModelCache::open(directory.clone()).unwrap();
    let model = preload.prepare(&path).unwrap().into_current(&path).unwrap();
    assert_eq!(model.mesh.indices, serial.mesh.indices);
    assert_eq!(bytemuck::cast_slice::<_, u8>(&model.mesh.vertices), bytemuck::cast_slice::<_, u8>(&serial.mesh.vertices));
    assert_eq!(model.material.name, serial.material.name);

    let original = fs::read(&path).unwrap();
    let alternate = fixture.directory.join("alternate.glb");
    fs::write(&alternate, &original).unwrap();
    assert!(preload.prepare(&path).unwrap().into_current(&alternate).is_none());
    #[cfg(unix)]
    {
        let staged = preload.prepare(&path).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&alternate, &path).unwrap();
        assert!(preload.prepare(&path).is_none());
        assert!(staged.into_current(&path).is_none());
        fs::remove_file(&path).unwrap();
        fs::write(&path, &original).unwrap();
    }

    let staged = preload.prepare(&path).unwrap();
    let mtime = fs::metadata(&path).unwrap().modified().unwrap();
    fixture.set_float(0, 0.25);
    let replacement = fixture.glb_bytes();
    assert_eq!(replacement.len(), original.len());
    assert_ne!(replacement, original);
    fs::write(&path, replacement).unwrap();
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_modified(mtime).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    assert_ne!(cook_gltf_model(&path, 0).unwrap().mesh.vertices[0].position, serial.mesh.vertices[0].position);
    assert!(staged.into_current(&path).is_none());
    assert!(preload.prepare(&path).is_none());
    fs::write(&path, &original).unwrap();

    let staged = preload.prepare(&path).unwrap();
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(512 * 1024 + 1).unwrap();
    assert!(preload.prepare(&path).is_none());
    assert!(staged.into_current(&path).is_none());
    fs::write(&path, &original).unwrap();

    let shard = fs::read_dir(&directory).unwrap().next().unwrap().unwrap().path();
    let entry = fs::read_dir(shard).unwrap().next().unwrap().unwrap().path();
    let original = fs::read(&entry).unwrap();
    fs::write(&entry, b"broken cache").unwrap();
    assert!(preload.prepare(&path).is_none());
    assert_eq!(fs::read(&entry).unwrap(), b"broken cache");
    fs::write(&entry, original).unwrap();

    fixture.gltf();
    fs::write(&path, fixture.glb_bytes()).unwrap();
    cached_cook_gltf_model(&cache, &path, 0).unwrap();
    assert!(preload.prepare(&path).is_none());
}

#[test]
fn static_preload_rejects_a_compressed_payload_over_its_limit() {
    let payload = vec![0; 32 * 1024];
    let encoded = crate::cooker::envelope::encode_native(&[0; 32], &payload).unwrap();
    assert!(encoded.len() < 1024);
    assert!(crate::cooker::envelope::decode_bounded(&encoded, 1024).is_err());
    assert_eq!(&*crate::cooker::envelope::decode_bounded(&encoded, payload.len()).unwrap().payload, payload.as_slice());
}
