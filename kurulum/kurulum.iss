; Cuby Zip kurulum programı. Önce "cargo build --release", sonra: ISCC kurulum\kurulum.iss
; Derleme başka klasöre yapıldıysa: ISCC /DKaynak=D:\yol\release kurulum\kurulum.iss
#define Ad "Cuby Zip"
#define Kimlik "8E0C6A51-3B7D-4F7E-9C55-2D1B7A64C0B2"
#define Exe "CubyZip.exe"
#ifndef Kaynak
  #define Kaynak SourcePath + "..\target\release"
#endif
#define Surum GetStringFileInfo(Kaynak + "\" + Exe, "ProductVersion")
#define Site "https://github.com/mstfb1459-bit/cuby-zip"
#ifndef Cikti
  #define Cikti SourcePath + "..\indir"
#endif
#define CiktiAdi "CubyZip-Setup"
#define Simge SourcePath + "logo.ico"
#define Resim SourcePath + "logo.png"
#define YanResim SourcePath + "yan.png"
#define Kilit "Local\Corseus.CubyZip"
#define Veri "{localappdata}\Corseus\CubyZip"
#define Kabuk

#include "sablon.iss"

[Files]
Source: "{#Kaynak}\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Kaynak}\cz.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion