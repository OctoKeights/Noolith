#pragma once

#include "CoreMinimal.h"

#include "noolith.h"

/** The core's text as an FString: UTF-8, or the games' own Windows-1251 (Russian) when it isn't. */
NOOLITHSCRIPT_API FString NoolithToString(NoolithStr Text);

/** An FString as UTF-8 for the core, for as long as this lives (a call's argument). */
class FNoolithUtf8
{
public:
	explicit FNoolithUtf8(const FString& Text) : Converted(*Text) {}
	FNoolithUtf8(const FNoolithUtf8&) = delete;
	FNoolithUtf8& operator=(const FNoolithUtf8&) = delete;

	NoolithStr Str() const { return NoolithStr{Converted.Get(), static_cast<size_t>(Converted.Length())}; }

private:
	FTCHARToUTF8 Converted;
};
