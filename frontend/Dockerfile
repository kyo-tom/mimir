FROM node:22-slim AS builder

WORKDIR /app

COPY package.json package-lock.json ./
RUN npm ci

COPY . .
RUN npx tsc --noEmit && npx vite build --outDir /dist


FROM nginx:1.27-alpine

COPY --from=builder /dist /usr/share/nginx/html
COPY nginx.conf /etc/nginx/templates/default.conf.template

ENV BACKEND_HOST=mimir-be
ENV BACKEND_PORT=8000

EXPOSE 80

CMD ["nginx", "-g", "daemon off;"]
