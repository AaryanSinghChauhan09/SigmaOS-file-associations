use file_associations::MimeApps;

#[test]
fn mimeapps_parse_defaults_and_candidates() {
    // Arrange
    let text = "[Default Applications]\ntext/html=firefox.desktop;\n\n[Added Associations]\ntext/html=lynx.desktop;\n";
    // Act
    let m = MimeApps::parse(text).unwrap();
    // Assert
    assert_eq!(m.default_app("text/html"), Some("firefox.desktop"));
    assert_eq!(
        m.candidates("text/html"),
        vec!["firefox.desktop", "lynx.desktop"]
    );
}

#[test]
fn set_default_persists_through_encode() {
    // Arrange
    let mut m = MimeApps::new();
    // Act
    m.set_default("image/png", "gimp.desktop");
    let back = MimeApps::parse(&m.encode()).unwrap();
    // Assert
    assert_eq!(back.default_app("image/png"), Some("gimp.desktop"));
}
