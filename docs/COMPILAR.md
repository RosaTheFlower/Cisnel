# Compilar o Cisnel

Precisa de Windows 10 ou mais novo, de 64 bits, e do [Rust](https://rustup.rs/) estável, 1.97 ou mais novo.

## O programa

A versão GNU do Rust precisa do `dlltool`, do `as`, do `ar` e do `ranlib`. Eles vêm no [w64devkit](https://github.com/skeeto/w64devkit/releases). Extraia em uma pasta e ponha a subpasta `bin` no `PATH` do terminal.

```powershell
rustup default stable-x86_64-pc-windows-gnu
$env:Path = "C:\w64devkit\bin;$env:Path"
cargo build --release --locked
./target/release/cisnel.exe
```

Isso já dá o editor completo, com desenho, Avançado, extensões, impressão e simulação. Para compilar sem a rede neural do Remover fundo, some `--no-default-features`. O recorte pelas cores continua.

## Componentes opcionais

Câmera, bordado e envio para a máquina usam [Python 3.13](https://www.python.org/) de 64 bits. O programa procura estas pastas dentro de `target`:

```powershell
# Câmera e foto da folha
py -3.13 -m pip install --only-binary=:all: --target target/vision-libs opencv-python-headless==4.12.0.88 numpy==2.2.6

# Bordado
py -3.13 -m pip install --only-binary=:all: --no-deps --target target/embroidery-libs pyembroidery==1.5.1

# Envio para a máquina, por USB e Bluetooth
py -3.13 -m pip install --only-binary=:all: --target target/plotter-libs pyusb==1.3.1 libusb-package==1.0.30.1 bleak==3.1.0
Copy-Item target/plotter-libs/libusb_package/libusb-1.0.dll target/plotter-libs/libusb-1.0.dll
curl.exe -fsSL https://codeload.github.com/fablabnbg/inkscape-silhouette/zip/308df83e4e2fb90bfd009b256c8d450971620552 -o target/transport.zip
tar.exe -xf target/transport.zip -C target
```

O próprio programa lê PDF e AI. EPS usa o [Ghostscript](https://ghostscript.com/) e CDR usa o [Inkscape](https://inkscape.org/), instalados em `C:\Program Files`.

## Testes

```powershell
cargo fmt --check
cargo clippy --locked --release --all-targets --all-features -- -D warnings
cargo test --locked --release
py -3.13 -B src/test_usbprint.py
```

Testes que dependem de um componente ausente são pulados. Para conferir a leitura com os seus arquivos STUDIO3, indique a pasta em `$env:CISNEL_STUDIO3_SAMPLES`. Nenhum teste envia trabalho para uma máquina.

## O EXE único

O `Cisnel.exe` publicado leva os componentes em um ZIP, gravado como recurso do executável. Os scripts que montam esse pacote ficam fora do repositório e acompanham cada versão, em um ZIP ao lado do EXE na página de [Releases](https://github.com/RosaTheFlower/Cisnel/releases).

Quem distribuir uma versão mudada deve definir `$env:CISNEL_FONTE` com o endereço do próprio código antes de compilar. Ele aparece em **Ajuda → Sobre o Cisnel**.

## O instalador

O `Cisnel-Instalador.exe` leva o mesmo `Cisnel.exe` e é feito com o [Inno Setup 7](https://jrsoftware.org/isinfo.php), pelo roteiro [`instalador/cisnel.iss`](../instalador/cisnel.iss). O teste `windows_release_icon`, com `$env:CISNEL_WINDOWS_ICON = "1"`, grava em `target` os ícones que ele usa.

```powershell
ISCC.exe /DVersao=0.16.0 /DExe=C:\pasta\Cisnel.exe /DSaida=C:\pasta /DArte=C:\projeto\target instalador\cisnel.iss
```

A instalação é por usuário, em `%LOCALAPPDATA%\Programs\Cisnel`. Assim o programa consegue trocar o próprio arquivo ao se atualizar.

## Publicar uma versão

O aviso de atualização lê a última versão da página de Releases. Para ele funcionar:

1. O repositório precisa ser público. Em um repositório privado, o programa não enxerga as versões.
2. A tag segue o número do `Cargo.toml`, como `v0.16.0`. Rascunho e pré-lançamento não são oferecidos.
3. O arquivo que a atualização procura se chama `Cisnel.exe`, também para quem instalou. O `Cisnel-Instalador.exe` vai ao lado, para quem baixa pela primeira vez. Uma cópia com Inkscape e Ghostscript vai junto como `Cisnel-completo.exe` e é oferecida a quem já usa a completa.
4. O texto da versão aparece no aviso, em **O que mudou**.

O programa confere o tamanho e o SHA-256 que o GitHub informa. Uma cópia feita com `CISNEL_FONTE` procura as versões no projeto indicado ali.
