using UnrealBuildTool;
using System.Collections.Generic;

public class NoolithEditorTarget : TargetRules
{
	public NoolithEditorTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Editor;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("Noolith");
	}
}
