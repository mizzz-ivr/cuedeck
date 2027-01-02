param([Parameter(Mandatory)][string]$Binary,[Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference='Stop'
$uuid='local.cuedeck.audio'
$plug=Join-Path $Destination "$uuid.sdPlugin"
New-Item -ItemType Directory -Path "$plug\icons" -Force|Out-Null
Copy-Item $Binary "$plug\cuedeck.exe" -Force
$icon=@{
mic='<rect x="62" y="23" width="20" height="35" rx="10"/><path d="M52 46a20 20 0 0 0 40 0M72 67v12m-12 0h24"/>'
qr='<rect x="49" y="21" width="46" height="60" rx="7"/><circle cx="72" cy="58" r="12"/><path d="M70 33h4"/>'
buds='<path d="M43 30a16 16 0 1 1-1 31h-5v12a5 5 0 0 1-10 0V46a16 16 0 0 1 16-16ZM101 30a16 16 0 1 0 1 31h5v12a5 5 0 0 0 10 0V46a16 16 0 0 0-16-16ZM51 43v6m42-6v6"/>'
mark='<path d="M53 79V22h38v57L72 65Z"/><path d="M65 43h14m-7-7v14"/>'
review='<rect x="40" y="26" width="64" height="45" rx="6"/><path d="m66 38 16 10-16 10zm-20 45h52m-35-5v10"/>'
other='<path d="M43 37h58l-13-13M101 63H43l13 13"/>'
}
function New-CueIcon($id,$glyph,$label,$color,$extra=''){
 $art=$icon[$glyph]+$extra
 $svg=@"
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 144 144" width="144" height="144">
<rect width="144" height="144" fill="#101829"/><rect x="16" y="8" width="112" height="4" fill="$color"/>
<g fill="none" stroke="$color" stroke-width="5" stroke-linecap="round" stroke-linejoin="round">$art</g>
<text font-family="Segoe UI,Arial,sans-serif" font-weight="bold" font-size="22" x="72" y="111" fill="white" text-anchor="middle">$label</text></svg>
"@
 $svg|Set-Content "$plug\icons\$id.svg" -Encoding utf8NoBOM
}
New-CueIcon qr qr 'QR30' '#52ecbb'
New-CueIcon buds buds 'BUDS' '#62c6ff'
New-CueIcon qroff qr 'QR30' '#70829d'
New-CueIcon budsoff buds 'BUDS' '#70829d'
New-CueIcon mic mic 'TALK' '#52ecbb'
New-CueIcon muted mic 'MUTED' '#ff616b' '<path d="M45 79l54-54"/>'
New-CueIcon unknown mic 'NO MIC' '#ffc669'
New-CueIcon output other 'OUTPUT' '#ffc669'
New-CueIcon mark mark 'MARK' '#ffc669'
New-CueIcon review review 'REVIEW' '#b8a5ff'
function New-CueAction($id,$label,$imgs,$tip){
 [ordered]@{UUID="$uuid.$id";Name=$label;Icon="icons/$($imgs[0])";Controllers=@('Keypad');DisableAutomaticStates=$true;Tooltip=$tip;States=@(foreach($img in $imgs){@{Image="icons/$img";ShowTitle=$false}})}
}
@{
 Name='CueDeck';UUID=$uuid;Description='Local game markers, recording timeline and Windows audio';Author='CueDeck';Version='0.2.1.0'
 Icon='icons/review';CodePath='cuedeck.exe';SDKVersion=2;Software=@{MinimumVersion='6.6'};OS=@(@{Platform='windows';MinimumVersion='10'})
 Actions=@(
  New-CueAction 'output' 'Output switch' @('qr','buds','output') 'QR30 / INZONE Buds Game'
  New-CueAction 'mic' 'Chat Mic' @('mic','muted','unknown') 'GoXLR Chat Mic mute / unmute'
  New-CueAction 'qr30' 'EDIFIER QR30' @('qroff','qr') 'Use EDIFIER QR30'
  New-CueAction 'buds' 'INZONE Buds Game' @('budsoff','buds') 'Use INZONE Buds Game'
  New-CueAction 'mark' 'Mark' @('mark') 'Mark this moment'
  New-CueAction 'review' 'Review' @('review') 'Open local timeline'
 )
}|ConvertTo-Json -Depth 12|Set-Content "$plug\manifest.json" -Encoding utf8NoBOM
