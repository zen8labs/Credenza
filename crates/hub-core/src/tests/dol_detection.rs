use crate::system::System;

#[test]
fn dol_is_only_gamecube_in_gc_folder() {
    // Test that .dol is recognized for GameCube
    assert!(System::GameCube.profile().own.contains(&"dol"));
    
    // Verify that .dol is not in the shared list, so it isn't guessed globally
    assert!(!System::GameCube.profile().shared.contains(&"dol"));
}