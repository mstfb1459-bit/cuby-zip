# Kurulumun ilk ve son sayfasındaki yan resmi logodan üretir: yan_resim.ps1 -logo logo.png -cikti yan.png -ust '#2b2f36' -alt '#14161a'
param([string]$logo,[string]$cikti,[string]$ust='#2b2f36',[string]$alt='#14161a')
Add-Type -AssemblyName System.Drawing
$l=[Drawing.Image]::FromFile((Resolve-Path -LiteralPath $logo).Path)
$b=New-Object Drawing.Bitmap 492,942
$g=[Drawing.Graphics]::FromImage($b); $g.InterpolationMode='HighQualityBicubic'; $g.PixelOffsetMode='HighQuality'
$r=New-Object Drawing.Rectangle 0,0,492,942
$f=New-Object Drawing.Drawing2D.LinearGradientBrush $r,([Drawing.ColorTranslator]::FromHtml($ust)),([Drawing.ColorTranslator]::FromHtml($alt)),90
$g.FillRectangle($f,$r); $g.DrawImage($l,96,321,300,300); $g.Dispose(); $l.Dispose()
$b.Save($cikti,[Drawing.Imaging.ImageFormat]::Png); $b.Dispose()