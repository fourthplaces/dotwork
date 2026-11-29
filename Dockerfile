# One image for local work: the server, the Reader and the Studio run together in it.
FROM node:22-slim
# pnpm is installed directly (not through corepack) so the build never stops to ask a question.
RUN npm install -g pnpm@10.28.0
ENV CI=true
WORKDIR /app
COPY . .
RUN pnpm install --frozen-lockfile
# On start: pick up any newly added libraries, then run all three, each watching its files.
CMD ["sh", "-c", "pnpm install --frozen-lockfile && pnpm dev"]
