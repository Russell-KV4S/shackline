# Shackline app

The Flutter interface over the Rust engine in `../engine`. Build and run it from the project folder:

```powershell
.\tools\build-app.ps1 -Run
```

Do not run `flutter build` here: the program contains ETSI's codec and must not be built inside the project (see [the codec study](../SHACKLINE-CODEC-STUDY.md)). `flutter analyze` and `flutter test` are fine.
