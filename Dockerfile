# syntax=docker/dockerfile:1
# NUSANTARA MCP — Node.js 24 (Alpine), multi-stage.
# Build:  docker build -t nusantara-mcp .
# Run:    docker run --rm --network host -e PORT=8096 -e MCP_HOST=0.0.0.0 \
#           -e NUSANTARA_API_BASE=http://127.0.0.1:8094 nusantara-mcp
# Atau pakai docker-compose.yml (cara yang disarankan di VPS).

FROM node:24-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY tsconfig.json ./
COPY src ./src
RUN npm run build

FROM node:24-alpine AS runtime
WORKDIR /app
ENV NODE_ENV=production
ENV PORT=8096
ENV MCP_HOST=0.0.0.0
ENV NUSANTARA_API_BASE=http://127.0.0.1:8094
COPY package.json package-lock.json ./
RUN npm ci --omit=dev
COPY --from=build /app/dist ./dist
COPY data ./data
USER node
EXPOSE 8096
CMD ["node", "dist/server.js"]
