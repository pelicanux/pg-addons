# Add-ons do PeliGames

Código e pacotes dos add-ons oficiais do [PeliGames](https://github.com/pelicanux/PeliGames), o launcher de jogos para Linux.

## Instalar

Abra o **Add-on Hub** no PeliGames, escolha o add-on e instale. O Hub mostra os add-ons já publicados em [Releases](https://github.com/pelicanux/pg-addons/releases) e avisa quando há versão nova. Para usar um pacote `.pg` que você baixou ou compilou, use **Importar add-on local**, no próprio Hub.

| Add-on | Para que serve |
|---|---|
| [Nexus Mods](addons/nexus/README.md) | Instalar e organizar mods do Nexus Mods em [239 jogos](docs/supported-games.md) |
| [DLSSNR · Mochizuki](addons/dlssnr-mochizuki/README.md) | Neural Rendering em placas AMD RX 9000 |
| [OptiScaler](addons/optiscaler/README.md) | Trocar o upscaling do jogo por outro compatível com a sua placa |
| [Apex Neural Rendering (ANR)](addons/anr/README.md) | Geração neural de quadros |
| [AFMF](addons/afmf/README.md) | Geração de quadros |
| [MAKO](addons/mako/README.md) | Geração de quadros e escala de imagem |
| [MangoHud](addons/mangohud/README.md) | FPS e desempenho na tela do jogo |
| [GPU Screen Recorder](addons/gpu-screen-recorder/README.md) | Gravar a tela e os jogos |

O código aqui é o da próxima versão do PeliGames, a 0.6, e nem todos os add-ons da lista foram publicados.

> **Jogos online:** mods, geração de quadros e overlays podem ser interpretados como trapaça por sistemas anti-cheat e levar ao banimento da conta. O uso em jogos online é por conta e risco de quem joga.

## Desenvolver

Cada add-on é um programa próprio, em `addons/<id>`:

- `service/`: o serviço em Rust, que descreve as telas e faz o trabalho;
- `core/`: as regras, quando ficam separadas do serviço;
- `ui/`: os textos em português e inglês;
- `manifest.native.json` e `store.json`: a identidade do pacote e a página no Hub.

O kit e as bibliotecas comuns vêm do repositório do PeliGames, na revisão indicada em cada `Cargo.toml`. Para testar um add-on:

```sh
cargo test --manifest-path addons/anr/service/Cargo.toml --features native-ui -- --test-threads=1
bun test tools    # as páginas do Hub
```

Rode um teste por vez, como no exemplo: alguns usam o mesmo estado do serviço.

Para mudar o kit e um add-on ao mesmo tempo, aponte para a sua cópia do PeliGames. O `Cargo.lock` do add-on muda com isso; desfaça a mudança dele antes de um commit:

```sh
cargo test --manifest-path addons/anr/service/Cargo.toml --features native-ui \
  --config 'patch."https://github.com/pelicanux/PeliGames".peligames-addon-kit.path="/caminho/PeliGames/addons/_infra/sdk"'
```

Quer criar um add-on seu? Siga o [guia do kit](https://github.com/pelicanux/PeliGames/blob/main/addons/_infra/README.md): ele cria o projeto e não precisa ficar neste repositório.

## Gerar os pacotes

Em um Linux compatível com os sistemas de destino, com Rust e Bun, e com a mesma pasta de compilação para todos:

1. Compile cada serviço e o empacotador do kit:

   ```sh
   export CARGO_TARGET_DIR="$PWD/target"
   for addon in addons/*/; do
     cargo build --release --locked --manifest-path "$addon/service/Cargo.toml" --features native-ui
   done
   cargo build --release --locked --manifest-path /caminho/PeliGames/addons/_infra/sdk/Cargo.toml
   ```

   O MangoHud usa um módulo do launcher, que precisa do verificador de instaladores: veja o [guia de compilação](https://github.com/pelicanux/PeliGames/blob/main/docs/compilation.md) do PeliGames.
2. Gere os avisos de licença das bibliotecas: `bun tools/license-notices.ts`.
3. Empacote: `bun tools/package-release.ts target PASTA_DE_SAIDA TAG_DA_RELEASE`. O comando confere cada pacote e o catálogo gerado.
4. Envie primeiro os pacotes para a release. Publique o `catalog.json` só quando eles puderem ser baixados e o tamanho e o SHA-256 forem os mesmos.

## Licença

GNU GPL 3.0: veja [LICENSE](LICENSE). Os componentes que os add-ons baixam mantêm as próprias licenças.
