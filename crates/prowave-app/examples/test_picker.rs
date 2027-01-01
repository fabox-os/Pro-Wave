use rfd::FileDialog;

fn main() {
    println!("Testing file picker (blocking)...");
    let start = std::time::Instant::now();
    let file = FileDialog::new().set_title("Test").pick_folder();
    let elapsed = start.elapsed();
    println!("Picker returned in {:?}: {:?}", elapsed, file);
}
