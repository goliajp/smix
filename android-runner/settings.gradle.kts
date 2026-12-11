// Mirrors the iOS runner's shape: a self-contained
// instrumentation test target that, when invoked via `adb shell am
// instrument`, starts an embedded HTTP server on port 28080 and keeps
// the process alive while serving routes (mirror /tree /find /tap
// /fill etc. — actual route impls land in c3c when fixture parity
// reached).

// Google's groups are asked of google() only, in both blocks. Asked of
// Maven Central first (directly or through the plugin portal's redirect),
// a 429 there ends the resolution before google() is tried. The rest of
// com.google (guava, protobuf, gson) lives on Maven Central, not google().
// pluginManagement is compiled apart from the script, so the filter is
// written twice.
pluginManagement {
    repositories {
        exclusiveContent {
            forRepository { google() }
            filter {
                includeGroupByRegex("com\\.android(\\..*)?")
                includeGroupByRegex("androidx\\..*")
                includeGroupByRegex("com\\.google\\.(android|firebase|mlkit)(\\..*)?")
            }
        }
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        exclusiveContent {
            forRepository { google() }
            filter {
                includeGroupByRegex("com\\.android(\\..*)?")
                includeGroupByRegex("androidx\\..*")
                includeGroupByRegex("com\\.google\\.(android|firebase|mlkit)(\\..*)?")
            }
        }
        mavenCentral()
    }
}

rootProject.name = "smix-android-runner"

include(":app")
include(":sdk")
include(":probe")
