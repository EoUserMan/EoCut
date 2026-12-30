# EO AI backend

O Worker recebe um pedido e metadados da timeline, chama a OpenAI Responses API e devolve um plano JSON validado. A chave da OpenAI fica somente no servidor — nunca dentro do APK ou do repositório.

## Configurar a chave da API (pelo celular ou navegador)

1. Crie uma API key no painel da OpenAI e copie-a uma única vez.
2. Abra o painel da Cloudflare e vá para **Workers & Pages**.
3. Abra o Worker **eocut-ai** e entre em **Settings → Variables and Secrets**.
4. Toque em **Add** e selecione o tipo **Secret**.
5. Nome: `OPENAI_API_KEY`. Valor: cole a chave da OpenAI. Salve.
6. Adicione outro Secret:
   - Nome: `EOCUT_ACCESS_TOKEN`
   - Valor: crie um token aleatório forte com pelo menos 24 caracteres.
7. Toque em **Deploy** para publicar as alterações.

Não cole a chave OpenAI no campo dentro do EoCut, em conversa, no GitHub ou no código. O campo do EoCut pede somente o token `EOCUT_ACCESS_TOKEN`, que é diferente da chave OpenAI.

## Publicar o Worker pelo painel Cloudflare (sem terminal)

1. No painel Cloudflare, abra **Workers & Pages → Create application → GitHub**.
2. Conecte o GitHub e escolha o repositório `EoUserMan/EoCut`.
3. Escolha a branch `feature/ai-prompt-workflow` para testar esta versão.
4. Configure **Root directory** como `backend`. O nome do Worker precisa ser `eocut-ai`, igual ao campo `name` de `backend/wrangler.toml`.
5. Deixe o Deploy command como `npx wrangler deploy` e selecione **Save and Deploy**.
6. Após a publicação, abra o Worker e adicione os dois Secrets indicados acima em **Settings → Variables and Secrets**. Faça o Deploy das mudanças.
7. Copie a URL HTTPS `workers.dev` que a Cloudflare mostrar.

A integração GitHub do Cloudflare faz deploy automático quando recebe novos commits na branch conectada. Depois que a versão for aprovada e integrada à branch principal, altere a branch conectada para `main`.

## Conectar o EoCut ao Worker

1. Copie a URL HTTPS do Worker publicado.
2. No painel EO AI do EoCut, preencha:
   - **URL do servidor**: URL HTTPS do Worker.
   - **Token EoCut do servidor**: o mesmo valor salvo no Secret `EOCUT_ACCESS_TOKEN`.
4. Escreva o pedido de edição e toque em **Executar IA**.

## Operações de timeline atualmente implementadas

Cada ação aponta para um `clip_id` real recebido nos metadados do projeto.

- `animation`: adiciona um preset de animação ao clipe alvo.
- `effect`: adiciona um efeito ao clipe alvo.
- `split`: divide o clipe em um deslocamento local em milissegundos.
- `trim_start` / `trim_end`: aparar o início ou o final do clipe.
- `delete`: remove o clipe.
- `duplicate`: duplica o clipe imediatamente depois do original.
- `move`: move o clipe para uma posição absoluta na timeline.

O Worker limita a quantidade de ações e valida os tipos, IDs e valores antes de devolver o plano. O app valida novamente e mostra quantas ações foram aplicadas.

## O que ainda não está implementado

A IA não deve afirmar que realizou operações que o editor ainda não suporta. Decodificação e reprodução de arquivos de vídeo/áudio, exportação final, texto, legendas, transições, máscaras, remoção de fundo e geração de novos quadros/poses ainda exigem ferramentas e partes próprias do motor de edição. A animação Corrida (Tween) aplicada a uma imagem estática movimenta a camada inteira; não articula pernas ou braços.

## Segurança e custos

- Nunca publique API keys ou tokens no GitHub.
- Use HTTPS e não compartilhe o token EoCut.
- Configure limites de uso e alertas de gastos no projeto da OpenAI antes de usar com frequência.
- Se uma chave for exposta, revogue-a e crie outra.
