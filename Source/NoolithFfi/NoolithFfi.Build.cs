using System;
using System.Diagnostics;
using System.IO;
using UnrealBuildTool;

// The game core in Rust (Rust/noolith-ffi): its C interface, include/noolith.h, and the static
// library cargo builds. The library is built here, before the modules that use it are compiled:
// cargo has to be installed (rustup, the MSVC toolchain on Windows). Set NOOLITH_SKIP_CARGO to
// link the library as it is without running cargo. The library calls LuaJIT without carrying it:
// a module linking this one has to depend on NoolithScript, which compiles LuaJIT and exports its
// API.
public class NoolithFfi : ModuleRules
{
	public NoolithFfi(ReadOnlyTargetRules Target) : base(Target)
	{
		Type = ModuleType.External;

		string Rust = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "..", "Rust"));
		PublicIncludePaths.Add(Path.Combine(Rust, "noolith-ffi", "include"));

		string Library;
		if (Target.Platform == UnrealTargetPlatform.Win64)
		{
			Library = Path.Combine(Rust, "target", "release", "noolith_ffi.lib");
			// What Rust's standard library needs of Windows (rustc --print native-static-libs).
			PublicSystemLibraries.AddRange(new string[] { "kernel32.lib", "advapi32.lib", "ntdll.lib", "userenv.lib", "ws2_32.lib", "dbghelp.lib", "bcrypt.lib", "synchronization.lib" });
		}
		else
		{
			Library = Path.Combine(Rust, "target", "release", "libnoolith_ffi.a");
		}

		if (Environment.GetEnvironmentVariable("NOOLITH_SKIP_CARGO") == null)
		{
			BuildLibrary(Rust);
		}
		if (!File.Exists(Library))
		{
			throw new BuildException("The game core's library is missing: " + Library + " (cargo build --release -p noolith-ffi in " + Rust + ")");
		}
		PublicAdditionalLibraries.Add(Library);
	}

	/** cargo build --release -p noolith-ffi: quick when nothing has changed. */
	private static void BuildLibrary(string Rust)
	{
		string Cargo = "cargo";
		string Home = Environment.GetEnvironmentVariable("CARGO_HOME");
		if (Home == null)
		{
			Home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".cargo");
		}
		string Installed = Path.Combine(Home, "bin", OperatingSystem.IsWindows() ? "cargo.exe" : "cargo");
		if (File.Exists(Installed))
		{
			Cargo = Installed;
		}

		ProcessStartInfo Start = new ProcessStartInfo(Cargo, "build --release -p noolith-ffi");
		Start.WorkingDirectory = Rust;
		// The script engine calls the LuaJIT the NoolithScript module compiles and exports: the
		// library is built without one of its own. (Environment, not EnvironmentVariables: that
		// one is a StringDictionary, from an assembly the rules aren't compiled against.)
		Start.Environment["NOOLITH_LUAJIT_EXTERNAL"] = "1";
		// Under Visual Studio's build, rustc takes these as a developer prompt's and links with
		// the LIB it inherits, which hasn't the Windows SDK's libraries (LNK1181 on kernel32.lib).
		// Without them it finds Visual Studio and the SDK itself, as from a plain command line.
		Start.Environment.Remove("VCINSTALLDIR");
		Start.Environment.Remove("VSTEL_MSBuildProjectFullPath");
		Start.UseShellExecute = false;
		Start.RedirectStandardOutput = true;
		Start.RedirectStandardError = true;
		Process Build;
		try
		{
			Build = Process.Start(Start);
		}
		catch (Exception Error)
		{
			throw new BuildException("cargo could not be run (" + Error.Message + "): install Rust (https://rustup.rs) to build the game core");
		}
		// Both streams are read at once: cargo writes its progress to the error stream, and one
		// left unread fills its pipe and stops cargo while the other is waited on.
		System.Threading.Tasks.Task<string> ErrorsRead = Build.StandardError.ReadToEndAsync();
		string Output = Build.StandardOutput.ReadToEnd();
		string Errors = ErrorsRead.Result;
		Build.WaitForExit();
		if (Build.ExitCode != 0)
		{
			throw new BuildException("cargo build --release -p noolith-ffi failed:\n" + Output + Errors);
		}
	}
}
