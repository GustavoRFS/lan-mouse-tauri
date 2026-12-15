# Migração da interface GTK para Tauri

## Intenção

Substituir a interface GTK/libadwaita do Lan Mouse por uma aplicação Tauri, mantendo paridade funcional no Linux e Windows e reutilizando o máximo possível dos crates e módulos Rust existentes. O serviço deve rodar no mesmo processo da aplicação Tauri quando esta precisar iniciá-lo. macOS e NixOS ficam fora da prioridade desta etapa, sem remoção do suporte existente e com retomada documentada.

## Estado atual

- O crate raiz contém a lógica de configuração, serviço, captura, emulação, áudio, rede, clipboard e transferência. O crate `lan-mouse-ipc` define `FrontendRequest` e `FrontendEvent`, já usados pela GTK para comandar o serviço e receber estado.
- A GUI GTK inicia um processo filho `daemon` quando não encontra um serviço ativo. O serviço usa `tokio::task::spawn_local` em diversos módulos e hoje encerra o loop principal ao receber Ctrl+C.
- `lan-mouse-gtk` mistura widgets GTK com integrações reaproveitáveis: tratamento de ofertas de arquivos e APIs Win32/macOS. O clipboard e o provedor de arquivos preguiçosos em Linux são acoplados a GDK/GLib.
- Manifestos, CI, instaladores e documentação atuais assumem GTK4/libadwaita.

## Objetivos

- Trocar GTK por uma interface web em Tauri v2 com TypeScript, React e Vite. O Linux usa callbacks de seleção GTK3 para ofertas lazy de clipboard, na mesma versão GTK3 já carregada pelo WebKit do Tauri; isso não mantém a interface GTK.
- Manter paridade com a interface existente em Linux e Windows: lista e configuração de clientes (hostname, porta, posição, layout de teclado e áudio), ativação e status, captura/emulação, clipboard de texto/imagem/arquivos, autorizações e fingerprints, descoberta e arranjo de monitores, notificações e tray.
- Preservar os crates `input-capture`, `input-emulation`, `input-event`, `lan-mouse-ipc`, `lan-mouse-proto`, `lan-mouse-transfer` e `lan-mouse-audio`, além dos módulos centrais de serviço/configuração sempre que suas dependências permitirem.
- Manter o contrato serializado `FrontendRequest`/`FrontendEvent` e o protocolo entre dispositivos sem alterações.
- Manter o modo CLI e o subcomando explícito `daemon` para uso sem interface.
- Remover o frontend GTK4/libadwaita e suas dependências de interface, atualizando os comandos de desenvolvimento, CI, releases e documentação para Tauri. No Linux, declarar WebKitGTK 4.1/GTK3 para Tauri e reutilizar GTK3 para as ofertas lazy de clipboard. macOS e NixOS ficam adiados e têm retomada descrita em `docs/tauri-migration-status.md`.

## Fora de escopo

- Mudanças no protocolo de rede, no formato de configuração ou na semântica de captura/emulação.
- Novos recursos de produto, suporte móvel ou mudança de comportamento dos backends por sistema operacional.
- Redesign funcional da experiência atual; a interface web pode reorganizar componentes, mas deve expor os mesmos controles e estados.

## Abordagens consideradas

1. **Serviço embutido com IPC interno (escolhida pelo usuário).** O Tauri inicia `Service` numa thread dedicada com runtime Tokio current-thread e `LocalSet`, quando não houver serviço ativo. A interface Rust do Tauri conecta ao listener IPC existente e traduz comandos/eventos para chamadas e eventos do Tauri. Não há subprocesso daemon para a instância iniciada pela GUI. Isto preserva `Service` e o contrato de frontend sem expor o estado interno do serviço à UI.
2. **Serviço embutido com chamadas diretas às estruturas internas.** Eliminaria o socket local, mas exigiria refatorar o estado privado de `Service`, os caminhos de eventos e o ciclo de vida das tarefas `!Send` para uma nova API de comandos. Isso altera mais módulos centrais e aumenta o acoplamento com Tauri.
3. **Serviço em subprocesso com IPC existente.** É o desenho atual e a mudança menos arriscada, mas não atende à escolha de executar o serviço dentro do processo Tauri.

## Decisões e restrições

- **Thread e shutdown do serviço:** não executar `Service` no runtime padrão do Tauri, pois a captura, emulação, áudio e rede usam tarefas `spawn_local`. Adicionar um caminho de encerramento explícito e graceful ao loop de `Service`; manter Ctrl+C para o modo daemon standalone. A thread do serviço terá `LocalSet` próprio.
- **Ponte interna:** conservar `AsyncFrontendListener` e `connect_async`. No Tauri, comandos Rust recebem `FrontendRequest`; um leitor assíncrono converte `FrontendEvent` em eventos Tauri. Isso permite reutilizar a lógica atual do serviço e deixa possível conectar um daemon externo já ativo.
- **Propriedade do serviço:** se já houver serviço ativo, a GUI conecta a ele e não o encerra ao sair. Se a GUI iniciar o serviço embutido, encerra-o graciosamente ao sair. Falha ao vincular o listener continua tratada como serviço já ativo, como hoje.
- **Integrações nativas:** substituir o tray de GTK pelo tray/menu bar do Tauri onde houver equivalência; portar ou extrair verificações e permissões de acessibilidade do macOS; reutilizar lógica Rust independente de GTK para ofertas de arquivo, fingerprint e saneamento de caminhos. Clipboard contínuo, imagens, lazy file offers e watcher Wayland precisam ser preservados por adaptadores nativos; `FrontendRequest` e eventos remotos existentes continuam sendo a interface para o serviço.
- **Frontend:** React/TypeScript/Vite para estado reativo e organização da tela; comandos Tauri para ações e eventos Tauri para estado do serviço. Os dados serializados reutilizam os tipos IPC sempre que compatíveis com o formato esperado no JavaScript.
- **Empacotamento:** substituir o caminho principal de build/publicação baseado em GTK4/libadwaita por Tauri em Linux e Windows; declarar WebKitGTK 4.1/GTK3 no build Linux. macOS e NixOS ficam adiados nesta etapa.

## Critérios de aceite

- O app Tauri inicia e encerra o serviço embutido sem deixar tarefas de captura, emulação, resolver DNS ou transferência ativas.
- Se um daemon já estiver ativo, o app usa esse serviço e não o interrompe ao fechar.
- A GUI mantém paridade com as funções listadas acima em Linux e Windows, inclusive clipboard de texto/imagem/arquivos e tray.
- O CLI, o modo daemon independente, o protocolo entre peers e a configuração TOML continuam compatíveis.
- Os fluxos de build e release ativos produzem a aplicação Tauri para Linux e Windows; o build Linux declara WebKitGTK 4.1/GTK3. macOS e NixOS podem ser retomados em uma etapa posterior.

## Deixado ao implementador

- Definir os nomes dos comandos e eventos Tauri, mantendo cada comando focado e mapeado para um `FrontendRequest`.
- Extrair integrações GTK-independentes para módulos/crates compartilhados; substituir dependências GDK que não possam ser usadas fora do frontend GTK.
- Adaptar particularidades de tray, clipboard, permissões e empacotamento por sistema operacional sem alterar o contrato de rede.
- Atualizar screenshots e exemplos de interface quando a nova tela estiver implementada.
