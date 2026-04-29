# LongCat API 申请与 Mimir 平台配置图文教程

本文档将指导您如何在 LongCat 平台注册并获取 API Key、申请提升调用额度，并将该 API Key 配置到 Mimir 平台中进行使用。

## 第一部分：获取 LongCat API Key

### 1. 登录 LongCat 平台

首先，打开 LongCat 平台的登录页面。输入您的手机号并获取短信验证码，完成登录。

![1](./longcat/1.png)

### 2. 进入 API 管理平台

登录成功进入聊天主界面后，点击页面右上角的 **「API Platform」**（带外链图标），进入 API 开发者控制台。

![2](./longcat/2.png)

### 3. 创建 API Key

进入 API 控制台后，在左侧导航栏找到并点击 **「API Keys」** 选项。

![3](./longcat/3.png)

在 API Keys 页面，点击右上角的黑色按钮 **「Create API Key」**。

![4](./longcat/4.png)

在弹出的创建窗口中，为您的 API Key 填写一个便于识别的名称（例如：`dtstack`），然后点击 **「Create」**。

![5](./longcat/5.png)

创建成功后，您将在列表中看到新生成的 API Key。点击 Key 右侧的 **「复制图标」** 将其复制到剪贴板。

![6](./longcat/6.png)

> ⚠️ **注意：** 请妥善保管您的 API Key，不要泄露给他人。

------

## 第二部分：申请更多 API 额度（按需）

### 4. 发起额度提升申请

如果您默认的 API 额度不足以满足使用需求，可以申请提升额度。在左侧导航栏点击 **「Usage」**，滚动到页面下方找到并点击 **「Request more quota」** 按钮。

![7](./longcat/7.png)

### 5. 填写申请表单

在弹出的表单中，如实填写您的相关信息：

- **Industry (行业)**：选择您所在的行业（如：Internet）
- **Company (公司)**：填写您的公司名称（如：dtstack）
- **Job Title (职位)**：选择您的职位属性
- **Usage (使用场景)**：简要描述您的使用用途（如：llm developer）

勾选同意使用条款后，点击 **「Submit」** 提交申请。审核通过后，您的免费额度将会提升。

![8](./longcat/8.png)

------

## 第三部分：在 Mimir 平台配置接入

### 6. 打开 Mimir 大模型配置

进入您的 Mimir 平台。点击页面左下角的个人菜单展开设置选项，选择 **「LLM 配置」**。

![9](./longcat/9.png)

### 7. 填写配置信息

在弹出的「LLM 配置」窗口中，按照以下参数进行填写：

- **协议**：选择 `Anthropic`
- **API Key**：粘贴您在第 3 步中从 LongCat 平台复制的 API Key
- **Model**：填写 `LongCat-Flash-Chat` （或您需要调用的具体模型名称）
- **Base URL**：填写 `https://api.longcat.chat/anthropic`

![10](./longcat/10.png)

确认信息无误后，点击右下角的 **「保存」** 按钮即可完成接入。现在您就可以在 Mimir 平台中使用 LongCat 提供的模型服务了！