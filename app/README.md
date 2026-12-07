# Shackline app

The Flutter interface over the Rust engine in `../engine`. Build and run it from the project folder:

```powershell
.\tools\build-app.ps1 -Run
```

Do not run `flutter build` here: the app must be built outside the project (and OneDrive), and the ETSI speech codec is built separately on each user's computer (see [the codec study](../SHACKLINE-CODEC-STUDY.md)). `flutter analyze` and `flutter test` are fine.
