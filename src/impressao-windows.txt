# SPDX-License-Identifier: GPL-3.0-or-later
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
$culture = [Globalization.CultureInfo]::InvariantCulture
$width = [single]::Parse($env:SR_WIDTH,$culture)*100/25.4
$height = [single]::Parse($env:SR_HEIGHT,$culture)*100/25.4
$doc = [Drawing.Printing.PrintDocument]::new()
$dialog = $null
# Dona invisivel: poe a janela de impressao na frente do Cisnel, que segue vivo.
$owner = [Windows.Forms.Form]::new()
$owner.TopMost = $true
$img = $null

# Aplica a escolha guardada. Impressora ou papel que nao existe mais e ignorado.
function Restore-Setup {
    $doc.DefaultPageSettings.Landscape = $width -gt $height
    if (-not $env:SR_SETUP) { return }
    $saved = $env:SR_SETUP | ConvertFrom-Json
    if ($saved.printer) {
        $before = $doc.PrinterSettings.PrinterName
        $doc.PrinterSettings.PrinterName = $saved.printer
        if (-not $doc.PrinterSettings.IsValid) { $doc.PrinterSettings.PrinterName = $before }
    }
    $page = $doc.PrinterSettings.DefaultPageSettings
    foreach ($paper in $doc.PrinterSettings.PaperSizes) {
        if ($paper.PaperName -eq $saved.paper) { $page.PaperSize = $paper; break }
    }
    foreach ($source in $doc.PrinterSettings.PaperSources) {
        if ($source.SourceName -eq $saved.source) { $page.PaperSource = $source; break }
    }
    $page.Landscape = [bool]$saved.landscape
    $doc.DefaultPageSettings = $page
}

try {
    $doc.DocumentName = 'Cisnel'
    if ($env:SR_MODE -eq 'setup') {
        $dialog = [Windows.Forms.PageSetupDialog]::new()
        Restore-Setup
        $dialog.Document = $doc
        # A arte sai no tamanho exato, a partir do canto da folha. Margem nao teria efeito.
        $dialog.AllowMargins = $false
        $dialog.AllowPrinter = $true
        if ($env:SR_CHECK -eq 'yes') { Write-Output 'ready'; return }
        if ($dialog.ShowDialog($owner) -ne [Windows.Forms.DialogResult]::OK) { return }
        $page = $doc.DefaultPageSettings
        $answer = [ordered]@{
            printer = $page.PrinterSettings.PrinterName
            paper = $page.PaperSize.PaperName
            source = $page.PaperSource.SourceName
            landscape = [bool]$page.Landscape
            size = @(($page.Bounds.Width*0.254), ($page.Bounds.Height*0.254))
        } | ConvertTo-Json -Compress
        # Base64 evita perder acentos na saida do console.
        Write-Output ([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($answer)))
        return
    }
    $img = [Drawing.Image]::FromFile($env:SR_PNG)
    $dialog = [Windows.Forms.PrintDialog]::new()
    Restore-Setup
    $dialog.Document = $doc
    $dialog.UseEXDialog = $true
    $dialog.AllowSomePages = $false
    $doc.add_PrintPage({
        param($sender,$event)
        $g = $event.Graphics
        $g.PageUnit = [Drawing.GraphicsUnit]::Display
        $g.TranslateTransform(-$event.PageSettings.HardMarginX,-$event.PageSettings.HardMarginY)
        $g.DrawImage($img,[Drawing.RectangleF]::new(0,0,$width,$height))
        $event.HasMorePages = $false
    })
    if ($env:SR_CHECK -eq 'yes') { Write-Output 'ready'; return }
    if ($dialog.ShowDialog($owner) -ne [Windows.Forms.DialogResult]::OK) {return}
    $bounds = $doc.DefaultPageSettings.Bounds
    if ($width -gt $bounds.Width+1 -or $height -gt $bounds.Height+1) {
        throw 'Papel menor que o projeto. Ajuste o tamanho e a orientacao da folha.'
    }
    $doc.Print()
    Write-Output 'printed'
} finally {
    if ($dialog) { $dialog.Dispose() }
    $owner.Dispose()
    $doc.Dispose()
    if ($img) { $img.Dispose() }
}
