import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val desktop = rootDir.resolve("../src-tauri")

// The key that published APKs are signed with (storeFile, storePassword, keyAlias, keyPassword). It is kept out of the
// repository: Android only installs an update that is signed with the same key as the version before.
val key = File(System.getProperty("user.home"), ".tinydictation/android-key.properties").takeIf { it.exists() }
    ?.let { f -> Properties().apply { f.reader().use(::load) } }

android {
    namespace = "app.tinydictation"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "app.tinydictation"
        minSdk = 33 // typing through an accessibility service's input connection
        targetSdk = 36
        versionCode = 302
        versionName = "0.3.2"
    }
    signingConfigs {
        if (key != null) create("release") {
            storeFile = file(key.getProperty("storeFile"))
            storePassword = key.getProperty("storePassword")
            keyAlias = key.getProperty("keyAlias")
            keyPassword = key.getProperty("keyPassword")
        }
    }
    // the same app, with the English model inside or without any
    flavorDimensions += "models"
    productFlavors {
        create("full") { dimension = "models" }
        create("lite") { dimension = "models" }
    }
    buildTypes {
        debug {
            applicationIdSuffix = ".debug" // next to the real app, never over it
            ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            ndk { abiFilters += "arm64-v8a" }
            // without the key, the debug one will do for your own phone
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

/** The Rust engine, as a library for each kind of processor. */
abstract class BuildEngine : Exec() {
    @get:OutputDirectory abstract val out: DirectoryProperty
}

/** The language catalog, and for the full app the English model that `node scripts/model.mjs` fetches. */
abstract class CopyModels : Copy() {
    @get:OutputDirectory abstract val out: DirectoryProperty
}

val engine = tasks.register<BuildEngine>("buildEngine") {
    workingDir = rootDir.resolve("engine")
    inputs.files(fileTree(workingDir) { exclude("target") }, fileTree(desktop.resolve("vendor/tinyasr/src")))
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
    out = layout.buildDirectory.dir("engine")
    commandLine("cargo", "ndk", "-t", "arm64-v8a", "-t", "x86_64", "-P", "33", "-o", out.get().asFile.path, "build", "--release", "--locked")
}

val catalog = tasks.register<CopyModels>("copyCatalog") {
    out = layout.buildDirectory.dir("models/lite")
    from(desktop.resolve("catalog.json"))
    into(out)
}

val models = tasks.register<CopyModels>("copyModels") {
    out = layout.buildDirectory.dir("models/full")
    val bundled = desktop.resolve("bundled")
    doFirst { check(bundled.resolve("en-ru-uk.tzf").exists()) { "Run `node scripts/model.mjs` in the main folder first." } }
    from(desktop.resolve("catalog.json"))
    from(bundled) {
        include("*.tzf", "*.onnx")
        into("models")
    }
    into(out)
}

androidComponents.onVariants { v ->
    v.sources.jniLibs?.addGeneratedSourceDirectory(engine, BuildEngine::out)
    v.sources.assets?.addGeneratedSourceDirectory(if (v.flavorName == "lite") catalog else models, CopyModels::out)
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2025.10.01"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.activity:activity-compose:1.11.0")
    testImplementation("junit:junit:4.13.2")
}
