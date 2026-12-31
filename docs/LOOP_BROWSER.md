# ProWave Loop Browser and All Files

The two right-hand control-bar panels have distinct jobs.

- **Loop Browser:** choose a folder containing your own or licensed loops/samples. ProWave remembers that folder and keeps folder navigation inside it. Select an audio file, use **Preview**/**Stop Preview**, and adjust **Preview Volume**. Double-click or click **Import** to add it. The preview stops when switching folders or closing the panel; it is device-only monitoring, not a track, and is excluded from recording/bounce and project meters.
- **All Files:** browse folders for importable audio, MIDI, score, REX and project files. Logic/GarageBand project bundles open as projects rather than being opened as folders. Audio files can also be auditioned without modifying the project. Choosing a folder in either panel uses the parented asynchronous picker.
- **Match Project Tempo** and **Match Project Key** are independent switches. Recognized CAF loop beat-count/key metadata is used to align an imported loop to the tempo map at its placement and transpose a tonal loop. Incompatible major/minor modes use the corresponding relative key, not chord rewriting. Flex rendering preserves the source and its original duration can be restored. Untagged, one-shot, unknown or out-of-range data is imported at its original timing/key. Full compatible short loops can also be previewed at the target tempo and key; excerpts of longer files keep their source timing/key.
- The preview is bounded to 20 seconds/2,880,000 frames. Changing the selection or cancelling discards stale background decoding. The monitor is not captured in exports. No external sound library, Apple content or third-party music generator is installed or bundled.

This initial implementation matches when auditioning or importing. Subsequent project tempo/key changes do not dynamically retarget previously imported loops. Full catalogue indexing, advanced search filters, drag-to-arrangement and additional metadata formats remain future work.

