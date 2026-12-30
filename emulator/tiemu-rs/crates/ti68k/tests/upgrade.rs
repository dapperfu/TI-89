use ti68k::Model;

#[test]
fn upgrade_replaces_the_ams_region_and_keeps_the_boot_block() {
    let mut machine = ti68k::Machine::new(Model::Ti89.layout());
    let mut image = vec![0x11; 16];
    image[0] = 0xAB;
    assert!(machine.install_upgrade(&image));
    assert_eq!(machine.rom()[0], 0xff);
    assert_eq!(machine.rom()[0x12000], 0xAB);
    assert_eq!(machine.rom()[0x1200f], 0x11);
    assert!(!machine.install_upgrade(&vec![0; machine.rom().len()]));
}
